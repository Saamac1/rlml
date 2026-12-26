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
        // sound files are not text
        if p.extension().is_some_and(|x| x == "mid") {
            continue;
        }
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

// ---- generation for tools (RLML-kartografi.md step 3b) ----

fn example(name: &str) -> MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let dir = repo.join("esimerkit").join(name);
    read_tree(&dir, &dir, &mut f.game);
    f
}

/// A generated map as map text loads back as a drawn map with the same
/// tiles, labels, entities and heights.
#[test]
fn a_generated_map_as_text_loads_back_the_same() {
    use rlml_core::rt::value::Pos;
    use rlml_core::rt::world::World;
    for (game, map, seed) in [("luolasto", "DUNGEON", 7), ("biomit", "EARTH", 3)] {
        let f = example(game);
        let (m, r) = rlml_core::check_game(&f, "game.rlml");
        assert!(!r.has_errors());
        let mut w = World::new_record(&m, seed, None, None).unwrap();
        let id = w.load_map(map).unwrap();
        // own heights and a wire too
        w.s.maps[id].set_height(1, 1, Some(4));
        w.s.maps[id].wires.push(((2, 1), "BELL".into()));
        let text = carto::map_state_text(&w, id);
        let copy = text.replacen(&format!("map {map} "), "map COPY ", 1);
        let mut g = f.clone();
        g.game.insert("maps/copy.rlml".into(), copy);
        let (m2, r2) = rlml_core::check_game(&g, "game.rlml");
        assert!(
            !r2.has_errors(),
            "{game}: {:#?}\n{text}",
            r2.errors().map(|d| d.to_string()).collect::<Vec<_>>()
        );
        let mut w2 = World::new_record(&m2, seed, None, None).unwrap();
        let id2 = w2.load_map("COPY").unwrap();
        let (a, b) = (&w.s.maps[id], &w2.s.maps[id2]);
        assert_eq!((a.width, a.height), (b.width, b.height));
        assert_eq!(a.tiles, b.tiles, "{game}: the tiles");
        let mut la = a.labels.clone();
        let mut lb = b.labels.clone();
        la.sort();
        lb.sort();
        assert_eq!(la, lb, "{game}: the labels");
        assert_eq!(b.own_height(1, 1), Some(4));
        assert_eq!(b.wires, vec![((2, 1), "BELL".to_string())]);
        let kinds = |w: &World, id| {
            let mut v: Vec<(i32, i32, String)> =
                w.s.entities_on(id)
                    .into_iter()
                    .map(|e| {
                        let p: Pos = w.s.at(e).unwrap();
                        (p.x, p.y, w.s.get(e).kind.clone())
                    })
                    .collect();
            v.sort();
            v
        };
        assert_eq!(kinds(&w, id), kinds(&w2, id2), "{game}: the entities");
    }
}

#[test]
fn generate_gives_json_for_a_generator_with_knobs() {
    let f = example("biomit");
    let out = carto::generate_json(
        &f,
        "game.rlml",
        "STD.MARSH_MAP",
        &[("trees".into(), "80%".into())],
        3,
        &["ground".into()],
    );
    for key in [
        "\"map\":\"map STD.MARSH_MAP size 64x30",
        "\"width\":64,\"height\":30",
        "\"stats\":{\"generator\":\"STD.MARSH_MAP\",\"tried\":1",
        "\"locals\":[{\"name\":\"ground\",\"kind\":\"field\"}",
        "\"shown\":{\"ground\":{\"kind\":\"field\",\"width\":64,\"height\":30,\"values\":[",
    ] {
        assert!(out.contains(key), "{key}\n{}", &out[..400.min(out.len())]);
    }
    let heights = out
        .split("\"heights\":[")
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap();
    assert_eq!(heights.split(',').count(), 64 * 30);
    // a wrong knob and a wrong name are errors with the game's report
    let bad = carto::generate_json(
        &f,
        "game.rlml",
        "STD.MARSH_MAP",
        &[("wet".into(), "1".into())],
        3,
        &[],
    );
    assert!(
        bad.starts_with("{\"error\":\"generator `STD.MARSH_MAP` has no parameter `wet`\""),
        "{bad}"
    );
    let bad = carto::generate_json(&f, "game.rlml", "NOWHERE", &[], 3, &[]);
    assert!(bad.starts_with("{\"error\":"), "{bad}");
    // the knobs
    let g = carto::generators_json(&f, "game.rlml");
    assert!(
        g.contains("{\"name\":\"STD.ASHLANDS_MAP\",\"file\":\"<engine>/lib/std/biomes.rlml\"")
            && g.contains(
                "{\"name\":\"cracks\",\"type\":\"number\",\"default\":\"1\",\"in\":\"0..3\"}"
            ),
        "{g}"
    );
}
