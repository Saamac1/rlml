//! Map editing for Kartografi in the browser (RLML-kartografi.md K10,
//! step 3a): the core's `carto` functions with their results as JSON, so
//! the page reads them with `JSON.parse`. The wasm glue only passes the
//! bundle's files and the strings through.

use rlml_core::load::MemFiles;

pub use rlml_core::carto::{diagnostics_json as diagnostics, json_str};

/// `{"maps": [...], "diagnostics": [...]}` for the game's own maps.
pub fn project(files: &MemFiles, main: &str) -> String {
    rlml_core::carto::project_json(files, main)
}

/// The load and check report of the game as it is in `files`.
pub fn check(files: &MemFiles, main: &str) -> String {
    rlml_core::carto::check_json(files, main)
}

/// `{"generators": [...], "diagnostics": [...]}`: the knobs (step 3b).
pub fn generators(files: &MemFiles, main: &str) -> String {
    rlml_core::carto::generators_json(files, main)
}

/// One generation as `rlml gen --json` prints it (step 3b).
pub fn generate(
    files: &MemFiles,
    main: &str,
    name: &str,
    args: &[(String, String)],
    seed: u64,
    show: &[String],
) -> String {
    rlml_core::carto::generate_json(files, main, name, args, seed, show)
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
