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
    /// The drawing's width and height; a generated map's generator's
    /// `size`.
    pub width: usize,
    pub height: usize,
    /// A generated map's generator, by full name.
    pub generator: Option<String>,
}

/// A generated map's generator and its `size`, from the map's line.
fn generator_of(
    m: &crate::model::Model,
    def: &crate::model::Def,
) -> Option<(String, usize, usize)> {
    use crate::rs::ast::{ExprKind, ItemKind};
    let crate::model::Source::Decl(d) = &def.source else {
        return None;
    };
    let ItemKind::Map { generate, .. } = &d.item.kind else {
        return None;
    };
    let ExprKind::Call(f, _) = &generate.kind else {
        return None;
    };
    let ExprKind::Name { name, root } = &f.kind else {
        return None;
    };
    let written = if *root {
        format!(".{name}")
    } else {
        name.clone()
    };
    let g = m
        .resolve_kind(d.namespace.as_deref(), &written, &[Kind::Generator])
        .ok()?;
    let size = match &g.source {
        crate::model::Source::Decl(gd) => match &gd.item.kind {
            ItemKind::Generator { params, size, .. } => crate::rs::ast::default_size(params, size),
            _ => (0, 0),
        },
        _ => (0, 0),
    };
    Some((g.full.clone(), size.0 as usize, size.1 as usize))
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
                    generator: None,
                });
            }
            None => {
                let g = generator_of(&m, def);
                out.push(MapEntry {
                    name: def.full.clone(),
                    kind: "generated".into(),
                    file: def.file.clone(),
                    first: 0,
                    last: 0,
                    width: g.as_ref().map_or(0, |g| g.1),
                    height: g.as_ref().map_or(0, |g| g.2),
                    generator: g.map(|g| g.0),
                })
            }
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
    let generator = m
        .generator
        .as_deref()
        .map_or(String::new(), |g| format!(",\"generator\":{}", json_str(g)));
    format!(
        "{{\"name\":{},\"kind\":{},\"file\":{},\"first\":{},\"last\":{},\"width\":{},\"height\":{}{generator}}}",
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

// ---- generation for tools (RLML-kartografi.md step 3b) ----

/// The game's generators with their knobs:
/// `{"generators": [{name, file, line, width, height, params: [{name, type,
/// default, in}]}], "diagnostics": [...]}`. `in` is a parameter's range
/// (`in 0..3`, RS 2.5), which a tool offers as the knob's ends.
pub fn generators_json(files: &dyn Files, main: &str) -> String {
    let (m, report) = crate::check_game(files, main);
    let mut rows = vec![];
    for d in m.defs.values().filter(|d| d.kind == Kind::Generator) {
        let crate::model::Source::Decl(decl) = &d.source else {
            continue;
        };
        let crate::rs::ast::ItemKind::Generator { params, size, .. } = &decl.item.kind else {
            continue;
        };
        // an expression as written, without the outer parentheses a range
        // prints with
        let opt = |e: &Option<crate::rs::ast::Expr>| match e {
            Some(e) => {
                let t = e.to_string();
                let t = t
                    .strip_prefix('(')
                    .and_then(|t| t.strip_suffix(')'))
                    .filter(|t| !t.contains('(') && !t.contains(')'))
                    .unwrap_or(&t);
                json_str(t)
            }
            None => "null".into(),
        };
        let ps: Vec<String> = params
            .iter()
            .map(|p| {
                format!(
                    "{{\"name\":{},\"type\":{},\"default\":{},\"in\":{}}}",
                    json_str(&p.name),
                    json_str(&p.ty.to_string()),
                    opt(&p.default),
                    opt(&p.within)
                )
            })
            .collect();
        let (w, h) = crate::rs::ast::default_size(params, size);
        rows.push(format!(
            "{{\"name\":{},\"file\":{},\"line\":{},\"width\":{w},\"height\":{h},\"params\":[{}]}}",
            json_str(&d.full),
            json_str(&d.file),
            d.line,
            ps.join(",")
        ));
    }
    format!(
        "{{\"generators\":[{}],\"diagnostics\":{}}}",
        rows.join(","),
        diagnostics_json(&report)
    )
}

/// Generates `name`, a generator or a map, alone with seed `seed` and the
/// parameters `args` (`("wet", "70%")`) in place of the map line's, and
/// gives the map as map text with its figures, cell heights and locals:
/// `{"map", "width", "height", "stats", "heights", "locals", "shown",
/// "warnings", "diagnostics"}`, or `{"error", "diagnostics"}`. `show`
/// names the locals or map variables to give whole: a field as its values
/// 0–65535, an area as its cells.
pub fn generate_json(
    files: &dyn Files,
    main: &str,
    name: &str,
    args: &[(String, String)],
    seed: u64,
    show: &[String],
) -> String {
    let (m, report) = crate::check_game(files, main);
    let fail = |e: &str, report: &Report| {
        format!(
            "{{\"error\":{},\"diagnostics\":{}}}",
            json_str(e),
            diagnostics_json(report)
        )
    };
    if report.has_errors() {
        return fail("the game has load errors", &report);
    }
    let def = match m.resolve(None, name) {
        Ok(d) if matches!(d.kind, Kind::Generator | Kind::Map) => d.clone(),
        Ok(d) => {
            return fail(
                &format!("`{name}` is a {}, not a generator or a map", d.kind),
                &report,
            );
        }
        Err(e) => return fail(&e, &report),
    };
    let mut w = match crate::rt::world::World::new_record(&m, seed, None, None) {
        Ok(w) => w,
        Err(e) => return fail(&e, &report),
    };
    w.gen_set = args
        .iter()
        .map(|(k, v)| (k.clone(), crate::rt::generate::literal(&m, v)))
        .collect();
    w.gen_capture = true;
    let made = match def.kind {
        Kind::Generator => w.run_generator(&def.full, &def.full, vec![], false, None),
        _ => w.load_map(&def.full),
    };
    let id = match made {
        Ok(id) => id,
        Err(e) => {
            let mut out = fail(&e, &report);
            if let Some(st) = &w.gen_last {
                out.insert_str(out.len() - 1, &format!(",\"stats\":{}", stats_json(st)));
            }
            return out;
        }
    };
    let map = &w.s.maps[id];
    let (width, height) = (map.width, map.height);
    let heights: Vec<String> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            w.cell_height(crate::rt::value::Pos { map: id, x, y })
                .to_string()
        })
        .collect();
    let mut locals = vec![];
    let mut shown = vec![];
    let vars: Vec<(String, crate::rt::value::Value)> = map.vars.clone();
    for (n, v) in w.gen_locals.iter().chain(vars.iter()) {
        let kind = value_kind(v);
        if !locals
            .iter()
            .any(|l: &String| l.starts_with(&format!("{{\"name\":{},", json_str(n))))
        {
            locals.push(format!("{{\"name\":{},\"kind\":\"{kind}\"}}", json_str(n)));
        }
        if show.iter().any(|s| s == n)
            && !shown
                .iter()
                .any(|s: &String| s.starts_with(&format!("{}:", json_str(n))))
        {
            shown.push(format!("{}:{}", json_str(n), value_json(v)));
        }
    }
    format!(
        "{{\"map\":{},\"width\":{width},\"height\":{height},\"stats\":{},\"heights\":[{}],\"locals\":[{}],\"shown\":{{{}}},\"warnings\":[{}],\"diagnostics\":{}}}",
        json_str(&map_state_text(&w, id)),
        w.gen_last
            .as_ref()
            .map(stats_json)
            .unwrap_or_else(|| "null".into()),
        heights.join(","),
        locals.join(","),
        shown.join(","),
        w.warnings
            .iter()
            .map(|s| json_str(s))
            .collect::<Vec<_>>()
            .join(","),
        diagnostics_json(&report)
    )
}

fn stats_json(s: &crate::rt::generate::GenStats) -> String {
    let fails: Vec<String> = s
        .fails
        .iter()
        .map(|(l, n)| format!("\"{l}\":{n}"))
        .collect();
    format!(
        "{{\"generator\":{},\"tried\":{},\"fails\":{{{}}},\"chosen\":{},\"fell_back\":{}}}",
        json_str(&s.generator),
        s.tried,
        fails.join(","),
        s.chosen
            .map_or("null".into(), |(k, sc)| format!("[{k},{sc}]")),
        s.fell_back.as_deref().map_or("null".into(), json_str)
    )
}

fn value_kind(v: &crate::rt::value::Value) -> &'static str {
    use crate::rt::value::Value;
    match v {
        Value::Field(_) => "field",
        Value::Area(_) => "area",
        Value::List(l) if !l.is_empty() && l.iter().all(|x| matches!(x, Value::Pos(_))) => "area",
        Value::List(l) if !l.is_empty() && l.iter().all(|x| matches!(x, Value::Area(_))) => "areas",
        _ => "value",
    }
}

/// A field as its values, an area (or a route, or a list of areas) as its
/// cells, another value as its text.
fn value_json(v: &crate::rt::value::Value) -> String {
    use crate::rt::value::Value;
    let cells = |cs: &mut dyn Iterator<Item = (i32, i32)>| {
        cs.map(|(x, y)| format!("[{x},{y}]"))
            .collect::<Vec<_>>()
            .join(",")
    };
    match v {
        Value::Field(f) => format!(
            "{{\"kind\":\"field\",\"width\":{},\"height\":{},\"values\":[{}]}}",
            f.width,
            f.height,
            f.values
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
        Value::Area(a) => format!(
            "{{\"kind\":\"area\",\"cells\":[{}]}}",
            cells(&mut a.cells().iter().map(|c| (c.x, c.y)))
        ),
        Value::List(l) if value_kind(v) != "value" => format!(
            "{{\"kind\":\"area\",\"cells\":[{}]}}",
            cells(&mut l.iter().flat_map(|x| match x {
                Value::Pos(p) => vec![(p.x, p.y)],
                Value::Area(a) => a.cells().iter().map(|c| (c.x, c.y)).collect(),
                _ => vec![],
            }))
        ),
        v => format!(
            "{{\"kind\":\"value\",\"text\":{}}}",
            json_str(&crate::rt::inspect::show(v))
        ),
    }
}

/// A map's state as map text (D 8.1): the drawing with a legend character
/// for each set of layer tiles, the game's ASCII glyph when it is free,
/// and `at:` rows for entities, labels, wires and own heights.
pub fn map_state_text(w: &crate::rt::world::World, id: crate::rt::value::MapId) -> String {
    let map = &w.s.maps[id];
    let default = w.default_layer();
    let layers = map.layers.len();
    let combo = |x: i32, y: i32| -> Vec<Option<String>> {
        (0..layers)
            .map(|l| map.tile(l, x, y).map(str::to_string))
            .collect()
    };
    const POOL: &str = ".#,;:~=+*%&$@!?^<>|-_/\\(){}[]0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut legend: Vec<(Vec<Option<String>>, char)> = vec![];
    let mut rows = vec![];
    for y in 0..map.height {
        let mut row = String::new();
        for x in 0..map.width {
            let c = combo(x, y);
            if c.iter().all(Option::is_none) {
                row.push(' ');
                continue;
            }
            let ch = match legend.iter().find(|(k, _)| *k == c) {
                Some((_, ch)) => *ch,
                None => {
                    let top = c.iter().rev().flatten().next().cloned().unwrap_or_default();
                    let glyph = w.glyph(&top);
                    let used = |ch: char| legend.iter().any(|(_, c)| *c == ch);
                    let ch = if glyph != '?' && glyph != ' ' && glyph != '`' && !used(glyph) {
                        glyph
                    } else {
                        POOL.chars().find(|ch| !used(*ch)).unwrap_or('?')
                    };
                    legend.push((c.clone(), ch));
                    ch
                }
            };
            row.push(ch);
        }
        rows.push(row);
    }
    let mut out = format!(
        "map {} size {}x{}\n\n```\n{}\n```\n\nlegend:\n",
        map.name,
        map.width,
        map.height,
        rows.join("\n")
    );
    for (c, ch) in &legend {
        let mut words = vec![c[default].clone().unwrap_or_else(|| "none".into())];
        for (l, t) in c.iter().enumerate() {
            if l != default
                && let Some(t) = t
            {
                words.push(map.layers[l].clone());
                words.push(t.clone());
            }
        }
        let lead = if *ch == ' ' {
            "' '".to_string()
        } else {
            ch.to_string()
        };
        out.push_str(&format!("- {lead} {}\n", words.join(" ")));
    }
    // at: one row a cell, in reading order
    let mut at: std::collections::BTreeMap<(i32, i32), Vec<String>> = Default::default();
    for &((x, y), h) in &map.heights {
        at.entry((y, x)).or_default().push(format!("height {h}"));
    }
    for e in w.s.entities_on(id) {
        if let Some(p) = w.s.at(e)
            && matches!(w.s.get(e).place, crate::rt::state::Place::Map(_))
        {
            let words = at.entry((p.y, p.x)).or_default();
            if !words.iter().any(|w| w.starts_with("with ")) {
                words.push(format!("with {}", w.s.get(e).kind));
            }
        }
    }
    for (l, cells) in &map.labels {
        for &(x, y) in cells {
            let words = at.entry((y, x)).or_default();
            if !words.iter().any(|w| w.starts_with("as ")) {
                words.push(format!("as {l}"));
            }
        }
    }
    for ((x, y), wire) in &map.wires {
        at.entry((*y, *x)).or_default().push(format!("wire {wire}"));
    }
    if !at.is_empty() {
        out.push_str("\nat:\n");
        for ((y, x), mut words) in at {
            // the order of the row's parts: height, with, as, wire (D 8.9)
            words.sort_by_key(|w| {
                ["height", "with", "as", "wire"]
                    .iter()
                    .position(|k| w.starts_with(k))
            });
            out.push_str(&format!("- {x},{y} {}\n", words.join(" ")));
        }
    }
    out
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
