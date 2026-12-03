//! Map editing for tools (RLML-kartografi.md K10, step 3a): which maps a
//! project has and on which lines, a map's block as text, and a new block
//! put in place of the old one so that the rest of the file stays as it
//! was, byte for byte.
//!
//! A map's block is its header, its drawing with the fences around it, and
//! its rows and sections (`legend:`, `areas:`, `at:`, `vars:` …), from the
//! header to the last of them (D 8.1). Comments and prose around the block
//! belong to the file, not to the map.

use crate::error::{Level, Report};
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

/// A new map's block: a floor walled round, `width`×`height` cells, with
/// the game's wall and floor tiles in its legend (step 8a, a new map).
pub fn new_map(name: &str, width: usize, height: usize, wall: &str, floor: &str) -> String {
    let (w, h) = (width.max(3), height.max(3));
    let mut out = format!("map {name} size {w}x{h}\n\n```\n");
    for y in 0..h {
        let row: String = (0..w)
            .map(|x| {
                if y == 0 || y == h - 1 || x == 0 || x == w - 1 {
                    '#'
                } else {
                    '.'
                }
            })
            .collect();
        out.push_str(&row);
        out.push('\n');
    }
    out.push_str(&format!("```\n\nlegend:\n- # {wall}\n- . {floor}\n"));
    out
}

/// The tiles a game's maps most often give `#` and `.` in their legends,
/// or `WALL` and `FLOOR`.
pub fn wall_and_floor(m: &crate::model::Model) -> (String, String) {
    let mut counts: std::collections::BTreeMap<(String, String), usize> = Default::default();
    for def in m.defs.values() {
        if def.kind != Kind::Map || def.file.starts_with('<') {
            continue;
        }
        let Some(b) = def.block() else { continue };
        for item in b.sub("legend") {
            let (Some(ch), Some(tile)) = (item.word(0), item.word(1)) else {
                continue;
            };
            // only a plain tile row: `- # WALL`, not `- . FLOOR with KEY`
            if (ch == "#" || ch == ".") && item.word(2).is_none() {
                *counts
                    .entry((ch.to_string(), tile.to_string()))
                    .or_default() += 1;
            }
        }
    }
    let best = |ch: &str, fallback: &str| {
        counts
            .iter()
            .filter(|((c, _), _)| c == ch)
            .max_by_key(|(_, n)| **n)
            .map(|((_, t), _)| t.clone())
            .unwrap_or_else(|| fallback.to_string())
    };
    (best("#", "WALL"), best(".", "FLOOR"))
}

/// `src` (an empty string for a new file) with a new map's block added at
/// its end after a blank line. The block must be one map named `name`, and
/// the file must not have it yet.
pub fn add_map(file: &str, src: &str, name: &str, new_text: &str) -> Result<String, String> {
    if !src.trim().is_empty() {
        let parsed = parse(file, src)?;
        if block(&parsed, name).is_some() {
            return Err(format!("{file} has a map or prefab `{name}` already"));
        }
    }
    let fresh = parse(file, new_text)?;
    let blocks: Vec<&RawBlock> = fresh.blocks().collect();
    if blocks.len() != 1 || fresh.entries.len() != 1 {
        return Err(format!(
            "the new text of `{name}` must be one map block and nothing else"
        ));
    }
    let local = name.rsplit('.').next().unwrap_or(name);
    if blocks[0].kind != "map" || blocks[0].name != local {
        return Err(format!(
            "the new text is `{} {}`; it must be `map {local}`",
            blocks[0].kind, blocks[0].name
        ));
    }
    let eol = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let mut body: Vec<&str> = new_text.lines().collect();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    let mut out = src.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(eol);
        }
        if !out.ends_with(&format!("{eol}{eol}")) {
            out.push_str(eol);
        }
    }
    out.push_str(&body.join(eol));
    out.push_str(eol);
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

// ---- JSON for tools: Kartografi's page and the local server ----

/// A JSON string literal.
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn entry_json(m: &MapEntry) -> String {
    format!(
        "{{\"name\":{},\"kind\":{},\"file\":{},\"first\":{},\"last\":{},\"width\":{},\"height\":{}}}",
        json_str(&m.name),
        json_str(&m.kind),
        json_str(&m.file),
        m.first,
        m.last,
        m.width,
        m.height
    )
}

/// The report as `[{"level","file","line","message"}]`.
pub fn diagnostics_json(r: &Report) -> String {
    let rows: Vec<String> =
        r.0.iter()
            .map(|d| {
                let level = if d.level == Level::Error {
                    "error"
                } else {
                    "warning"
                };
                format!(
                    "{{\"level\":\"{level}\",\"file\":{},\"line\":{},\"message\":{}}}",
                    json_str(&d.file),
                    d.line,
                    json_str(&d.message)
                )
            })
            .collect();
    format!("[{}]", rows.join(","))
}

/// `{"maps": [...], "diagnostics": [...]}` for the game's own maps.
pub fn project_json(files: &dyn Files, main: &str) -> String {
    let (maps, report) = project(files, main);
    let maps: Vec<String> = maps.iter().map(entry_json).collect();
    format!(
        "{{\"maps\":[{}],\"diagnostics\":{}}}",
        maps.join(","),
        diagnostics_json(&report)
    )
}

/// The load and check report of the game as it is in `files`.
pub fn check_json(files: &dyn Files, main: &str) -> String {
    let (_, report) = crate::check_game(files, main);
    diagnostics_json(&report)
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
    fn a_new_map_goes_to_the_end_of_its_file() {
        let block = new_map("CELLAR", 5, 3, "WALL", "FLOOR");
        assert_eq!(
            block,
            "map CELLAR size 5x3\n\n```\n#####\n#...#\n#####\n```\n\nlegend:\n- # WALL\n- . FLOOR\n"
        );
        let out = add_map("k.rlml", SRC, "CELLAR", &block).unwrap();
        assert!(out.starts_with(SRC));
        assert_eq!(&out[SRC.len()..], format!("\n{block}"));
        assert_eq!(find("k.rlml", &out, "CELLAR"), Ok((32, 42)));
        // a new file is the block alone
        assert_eq!(add_map("new.rlml", "", "CELLAR", &block).unwrap(), block);
        assert!(
            add_map(
                "k.rlml",
                SRC,
                "DOCK",
                &new_map("DOCK", 3, 3, "WALL", "FLOOR")
            )
            .unwrap_err()
            .contains("has a map or prefab `DOCK` already")
        );
        assert!(
            add_map("k.rlml", SRC, "CELLAR", &block.replace("CELLAR", "ATTIC"))
                .unwrap_err()
                .contains("it must be `map CELLAR`")
        );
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
