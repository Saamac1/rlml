//! Map editing for tools (RLML-kartografi.md K10, step 3a): which maps a
//! project has and on which lines, a map's block as text, and a new block
//! put in place of the old one so that the rest of the file stays as it
//! was, byte for byte.
//!
//! A map's block is its header, its drawing with the fences around it, and
//! its rows and sections (`legend:`, `areas:`, `at:`, `vars:` …), from the
//! header to the last of them (D 8.1). Comments and prose around the block
//! belong to the file, not to the map.

use crate::error::Report;
use crate::load::{Files, Root};
use crate::model::Kind;
use crate::syntax::{self, RawBlock};

/// A map or prefab of a project (D 8.1, D 8.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapEntry {
    /// The full name, namespace included.
    pub name: String,
    /// `map`, `prefab` or `generated` (a RogueScript `map … generate`,
    /// RS 8.2, which has no block to edit).
    pub kind: String,
    /// The game file, relative to the game's folder.
    pub file: String,
    /// The block's first and last line, from 1; 0 for a generated map.
    pub first: usize,
    pub last: usize,
    /// The drawing's width and height.
    pub width: usize,
    pub height: usize,
}

/// The maps and prefabs in the game's own files, in file and line order,
/// and the load report. Maps from the engine's and the player's files are
/// left out: a tool edits the game.
pub fn project(files: &dyn Files, main: &str) -> (Vec<MapEntry>, Report) {
    let (m, report) = crate::check_game(files, main);
    let mut out = Vec::new();
    for def in m.defs.values() {
        if !matches!(def.kind, Kind::Map | Kind::Prefab) || def.file.starts_with('<') {
            continue;
        }
        match def.block() {
            Some(b) => {
                let Some(src) = files.read(Root::Game, &def.file) else {
                    continue;
                };
                let lines: Vec<&str> = src.lines().collect();
                let (first, last) = span(b, &lines);
                let width = b
                    .drawing
                    .iter()
                    .map(|r| r.chars().count())
                    .max()
                    .unwrap_or(0);
                out.push(MapEntry {
                    name: def.full.clone(),
                    kind: b.kind.clone(),
                    file: def.file.clone(),
                    first,
                    last,
                    width,
                    height: b.drawing.len(),
                });
            }
            None => out.push(MapEntry {
                name: def.full.clone(),
                kind: "generated".into(),
                file: def.file.clone(),
                first: 0,
                last: 0,
                width: 0,
                height: 0,
            }),
        }
    }
    out.sort_by(|a, b| (&a.file, a.first, &a.name).cmp(&(&b.file, b.first, &b.name)));
    (out, report)
}

/// The block of map or prefab `name` in a file's text, as text with a
/// final newline. `name` is the full name or the name without the file's
/// namespace.
pub fn map_text(file: &str, src: &str, name: &str) -> Result<String, String> {
    let (first, last) = find(file, src, name)?;
    let lines: Vec<&str> = src.lines().collect();
    let mut out = lines[first - 1..last].join("\n");
    out.push('\n');
    Ok(out)
}

/// `src` with the block of `name` replaced by `new_text`. The new text must
/// be one block of the same kind and name; everything else in the file
/// stays as it was, line endings included.
pub fn patch_map(file: &str, src: &str, name: &str, new_text: &str) -> Result<String, String> {
    let (first, last) = find(file, src, name)?;
    let (kind, local) = {
        let parsed = parse(file, src)?;
        let b = block(&parsed, name).ok_or_else(|| no_map(file, name))?;
        (b.kind.clone(), b.name.clone())
    };
    // the new block alone: one block of the same kind and name
    let fresh = syntax::parse(file, new_text).map_err(|e| {
        e.iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let blocks: Vec<&RawBlock> = fresh.blocks().collect();
    if blocks.len() != 1 || fresh.entries.len() != 1 {
        return Err(format!(
            "the new text of `{name}` must be one {kind} block and nothing else"
        ));
    }
    let b = blocks[0];
    if b.kind != kind || b.name != local {
        return Err(format!(
            "the new text is `{} {}`; it must stay `{kind} {local}`",
            b.kind, b.name
        ));
    }
    let crlf = src.contains("\r\n");
    let eol = if crlf { "\r\n" } else { "\n" };
    // keep the file's own lines, with their line ends, around the block
    let mut starts = vec![0];
    for (i, c) in src.char_indices() {
        if c == '\n' {
            starts.push(i + 1);
        }
    }
    let begin = starts[first - 1];
    let end = starts.get(last).copied().unwrap_or(src.len());
    let ended = src[..end].ends_with('\n');
    let mut body: Vec<&str> = new_text.lines().collect();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    let mut out = String::with_capacity(src.len() + new_text.len());
    out.push_str(&src[..begin]);
    out.push_str(&body.join(eol));
    if ended {
        out.push_str(eol);
    }
    out.push_str(&src[end..]);
    Ok(out)
}

/// The first and last line of `name`'s block in `src`.
pub fn find(file: &str, src: &str, name: &str) -> Result<(usize, usize), String> {
    let parsed = parse(file, src)?;
    let b = block(&parsed, name).ok_or_else(|| no_map(file, name))?;
    let lines: Vec<&str> = src.lines().collect();
    Ok(span(b, &lines))
}

fn parse(file: &str, src: &str) -> Result<syntax::ParsedFile, String> {
    syntax::parse(file, src).map_err(|e| {
        e.iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn no_map(file: &str, name: &str) -> String {
    format!("{file}: no map or prefab `{name}`")
}

fn block<'a>(parsed: &'a syntax::ParsedFile, name: &str) -> Option<&'a RawBlock> {
    parsed.blocks().find(|b| {
        matches!(b.kind.as_str(), "map" | "prefab")
            && (b.name == name
                || b.namespace
                    .as_deref()
                    .is_some_and(|ns| format!("{ns}.{}", b.name) == name))
    })
}

/// The block's lines: from the header to its last drawing line, closing
/// fence, row or section line.
fn span(b: &RawBlock, lines: &[&str]) -> (usize, usize) {
    let mut last = b.line;
    if !b.drawing.is_empty() {
        let end = b.drawing_line + b.drawing.len() - 1;
        last = last.max(end);
        // a fenced drawing ends at its closing fence
        if lines
            .get(end)
            .is_some_and(|l| l.trim_start().starts_with("```"))
        {
            last = last.max(end + 1);
        }
    }
    for item in &b.items {
        last = last.max(item.line);
    }
    for sub in &b.subs {
        last = last.max(sub.line);
        for item in &sub.items {
            last = last.max(item.line);
        }
    }
    (b.line, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "# Kartat\n\
\n\
> The harbour.\n\
\n\
map DOCK size 6x3\n\
\n\
```\n\
######\n\
#..S.#\n\
######\n\
```\n\
\n\
legend:\n\
- # WALL\n\
- . FLOOR\n\
- S FLOOR as START\n\
\n\
> Between the maps.\n\
\n\
map SHED\n\
\n\
```\n\
###\n\
#.#\n\
###\n\
```\n\
\n\
legend:\n\
- # WALL\n\
- . FLOOR\n";

    #[test]
    fn a_block_runs_from_its_header_to_its_last_row() {
        assert_eq!(find("k.rlml", SRC, "DOCK"), Ok((5, 16)));
        assert_eq!(find("k.rlml", SRC, "SHED"), Ok((20, 30)));
        let text = map_text("k.rlml", SRC, "DOCK").unwrap();
        assert!(text.starts_with("map DOCK size 6x3\n"));
        assert!(text.ends_with("- S FLOOR as START\n"));
    }

    #[test]
    fn the_same_text_back_changes_nothing() {
        for name in ["DOCK", "SHED"] {
            let text = map_text("k.rlml", SRC, name).unwrap();
            assert_eq!(patch_map("k.rlml", SRC, name, &text).unwrap(), SRC);
        }
    }

    #[test]
    fn a_new_cell_changes_one_line() {
        let text = map_text("k.rlml", SRC, "DOCK")
            .unwrap()
            .replace("#..S.#", "#.cS.#");
        let out = patch_map("k.rlml", SRC, "DOCK", &text).unwrap();
        let changed: Vec<(&str, &str)> = SRC
            .lines()
            .zip(out.lines())
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(changed, vec![("#..S.#", "#.cS.#")]);
        assert_eq!(SRC.lines().count(), out.lines().count());
    }

    #[test]
    fn crlf_lines_stay_crlf() {
        let src = SRC.replace('\n', "\r\n");
        let text = map_text("k.rlml", &src, "SHED").unwrap();
        assert_eq!(patch_map("k.rlml", &src, "SHED", &text).unwrap(), src);
    }

    #[test]
    fn the_new_text_keeps_its_kind_and_name() {
        let text = map_text("k.rlml", SRC, "SHED").unwrap();
        let renamed = text.replace("map SHED", "map BARN");
        assert!(
            patch_map("k.rlml", SRC, "SHED", &renamed)
                .unwrap_err()
                .contains("must stay `map SHED`")
        );
        let two = format!("{text}\n{text}");
        assert!(
            patch_map("k.rlml", SRC, "SHED", &two)
                .unwrap_err()
                .contains("one map block")
        );
        assert!(
            map_text("k.rlml", SRC, "CELLAR")
                .unwrap_err()
                .contains("no map or prefab `CELLAR`")
        );
    }
}
