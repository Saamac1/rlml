//! Map editing for Kartografi in the browser (RLML-kartografi.md K10,
//! step 3a): the core's `carto` functions with their results as JSON, so
//! the page reads them with `JSON.parse`. The wasm glue only passes the
//! bundle's files and the strings through.

use rlml_core::carto::{self, MapEntry};
use rlml_core::error::{Level, Report};
use rlml_core::load::MemFiles;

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

fn entry(m: &MapEntry) -> String {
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
pub fn diagnostics(r: &Report) -> String {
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
pub fn project(files: &MemFiles, main: &str) -> String {
    let (maps, report) = carto::project(files, main);
    let maps: Vec<String> = maps.iter().map(entry).collect();
    format!(
        "{{\"maps\":[{}],\"diagnostics\":{}}}",
        maps.join(","),
        diagnostics(&report)
    )
}

/// The load and check report of the game as it is in `files`.
pub fn check(files: &MemFiles, main: &str) -> String {
    let (_, report) = rlml_core::check_game(files, main);
    diagnostics(&report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_escaped() {
        assert_eq!(json_str("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
    }

    #[test]
    fn the_project_and_its_report_are_json() {
        let src = "game T\n- start HALL\n\nmap HALL\n\n```\n###\n#S#\n###\n```\n\nlegend:\n- # WALL\n- S FLOOR as START\n";
        let files = crate::bundle::files([("game.rlml".to_string(), src.to_string())], []);
        let out = project(&files, "game.rlml");
        assert!(
            out.starts_with(
                "{\"maps\":[{\"name\":\"HALL\",\"kind\":\"map\",\"file\":\"game.rlml\",\"first\":4,\"last\":14,\"width\":3,\"height\":3}]"
            ),
            "{out}"
        );
        assert!(out.ends_with("}"));
    }
}
