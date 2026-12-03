//! Map editing on real games (RLML-kartografi.md K10, step 3a): every map
//! of every example game comes back unchanged through `map_text` and
//! `patch_map`, and a changed cell changes one line of its file.
//!
//! More games can be named with `RLML_CARTO_GAMES=DIR[:DIR…]` (each with a
//! `game.rlml`), such as Kapteeni Aaltola's roguelike.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rlml_core::carto;
use rlml_core::load::MemFiles;

fn read_tree(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            read_tree(root, &p, out);
        } else if let Ok(text) = std::fs::read_to_string(&p) {
            out.insert(
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                text,
            );
        }
    }
}

fn games() -> Vec<PathBuf> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out: Vec<PathBuf> = std::fs::read_dir(repo.join("esimerkit"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("game.rlml").exists())
        .collect();
    out.sort();
    if let Ok(more) = std::env::var("RLML_CARTO_GAMES") {
        out.extend(more.split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
    }
    out
}

fn files(dir: &Path) -> MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    read_tree(dir, dir, &mut f.game);
    f
}

#[test]
fn every_map_comes_back_unchanged_and_one_cell_is_one_line() {
    let mut seen = 0;
    for dir in games() {
        let f = files(&dir);
        let (maps, report) = carto::project(&f, "game.rlml");
        assert!(
            !report.has_errors(),
            "{}: {:#?}",
            dir.display(),
            report.errors().map(|d| d.to_string()).collect::<Vec<_>>()
        );
        for m in maps.iter().filter(|m| m.kind != "generated") {
            seen += 1;
            let src = &f.game[&m.file];
            let place = format!("{}/{}:{}", dir.display(), m.file, m.first);
            let text =
                carto::map_text(&m.file, src, &m.name).unwrap_or_else(|e| panic!("{place}: {e}"));
            assert_eq!(text.lines().count(), m.last - m.first + 1, "{place}");
            let back = carto::patch_map(&m.file, src, &m.name, &text)
                .unwrap_or_else(|e| panic!("{place}: {e}"));
            assert!(back == *src, "{place}: the file changed");
            // change the first drawing cell that is not a space
            let Some((row, line)) =
                text.lines().enumerate().skip(1).find(|(_, l)| {
                    !l.trim().is_empty() && !l.starts_with("```") && !l.contains(' ')
                })
            else {
                continue;
            };
            let first = line.chars().next().unwrap();
            let other = if first == '#' { '.' } else { '#' };
            let changed: String = std::iter::once(other).chain(line.chars().skip(1)).collect();
            let mut lines: Vec<String> = text.lines().map(String::from).collect();
            lines[row] = changed.clone();
            let out = carto::patch_map(&m.file, src, &m.name, &(lines.join("\n") + "\n"))
                .unwrap_or_else(|e| panic!("{place}: {e}"));
            let diff: Vec<(&str, &str)> = src
                .lines()
                .zip(out.lines())
                .filter(|(a, b)| a != b)
                .collect();
            assert_eq!(diff, vec![(line, changed.as_str())], "{place}");
            assert_eq!(src.lines().count(), out.lines().count(), "{place}");
        }
    }
    assert!(seen >= 5, "{seen} maps");
}

#[test]
fn the_project_lists_maps_with_their_files_and_sizes() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let f = files(&repo.join("esimerkit/ryhma"));
    let (maps, _) = carto::project(&f, "game.rlml");
    let vault = maps.iter().find(|m| m.name == "VAULT").expect("VAULT");
    assert_eq!(vault.kind, "map");
    assert_eq!(vault.file, "maps/holvi.rlml");
    assert!(vault.first >= 1 && vault.last > vault.first);
    assert!(vault.width > 0 && vault.height > 0);
}
