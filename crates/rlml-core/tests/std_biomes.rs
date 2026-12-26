//! The standard library's biomes and world (STD 10.3): all ten biomes have
//! land in the world, each painter's own map is made with a start, and
//! the world is the same for the same seed.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::generate::preview;
use rlml_core::rt::value::Value;

fn read_tree(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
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
        } else {
            out.insert(
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                std::fs::read_to_string(&p).unwrap(),
            );
        }
    }
}

const GAME: &str = r#"game W
- start EARTH

include lib/std.rlml
include lib/std/biomes.rlml

settings
- style ascii
- language fi

tiles
- default blocks none lit

```roguescript
map EARTH generate STD.WORLD()
map M1 generate STD.MARSH_MAP()
map M2 generate STD.TAIGA_MAP()
map M3 generate STD.ASHLANDS_MAP()
map M4 generate STD.ISLANDS_MAP()
map M5 generate STD.DESERT_MAP()
map M6 generate STD.WOODLAND_MAP()
map M7 generate STD.TUNDRA_MAP()
map M8 generate STD.MOUNTAINS_MAP()
map M9 generate STD.JUNGLE_MAP()
map M10 generate STD.SAVANNA_MAP()
map SHARES generate SHARES_GEN()

// each biome's share of the world's land, by painter
generator SHARES_GEN() size 256x120:
    biomes = STD.PAINT_WORLD()
    land = tiles() - STD.SEA(STD.HEIGHT(land: 40%, islands: 16))
    map.ISLANDS = (biomes[STD.BIOME.ISLANDS] and land).count * 100 / land.count
    map.TAIGA = biomes[STD.BIOME.TAIGA].count * 100 / land.count
    map.ASHLANDS = biomes[STD.BIOME.ASHLANDS].count * 100 / land.count
    map.DESERT = biomes[STD.BIOME.DESERT].count * 100 / land.count
    map.MARSH = biomes[STD.BIOME.MARSH].count * 100 / land.count
    map.WOODLAND = biomes[STD.BIOME.WOODLAND].count * 100 / land.count
    map.TUNDRA = biomes[STD.BIOME.TUNDRA].count * 100 / land.count
    map.MOUNTAINS = biomes[STD.BIOME.MOUNTAINS].count * 100 / land.count
    map.JUNGLE = biomes[STD.BIOME.JUNGLE].count * 100 / land.count
    map.SAVANNA = biomes[STD.BIOME.SAVANNA].count * 100 / land.count
    map.LAND = land.count * 100 / tiles().count
```
"#;

fn model() -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), GAME.into());
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        !r.has_errors(),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
    m
}

#[test]
fn every_biome_has_land_in_the_world() {
    let m = model();
    for seed in [1, 2, 3] {
        let mut w = rlml_core::rt::world::World::new_record(&m, seed, None, None).unwrap();
        let id = w.load_map("SHARES").unwrap();
        let share = |k: &str| {
            w.s.maps[id]
                .vars
                .iter()
                .find(|(n, _)| n == k)
                .and_then(|(_, v)| v.as_number())
                .unwrap()
        };
        let land = share("LAND");
        assert!((30..=45).contains(&land), "seed {seed}: land {land}%");
        let names = [
            "ISLANDS",
            "TUNDRA",
            "MOUNTAINS",
            "ASHLANDS",
            "TAIGA",
            "DESERT",
            "JUNGLE",
            "MARSH",
            "SAVANNA",
            "WOODLAND",
        ];
        let shares: Vec<(&str, i64)> = names.iter().map(|b| (*b, share(b))).collect();
        for (b, s) in &shares {
            assert!(
                (2..=40).contains(s),
                "seed {seed}: {b} {s}% of the land: {shares:?}"
            );
        }
    }
}

#[test]
fn each_map_is_made_with_a_start() {
    let m = model();
    for map in [
        "EARTH", "M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9", "M10",
    ] {
        let p = preview(&m, map, 7, &[], None).unwrap_or_else(|e| panic!("{map}: {}", e.message));
        assert!(p.map.iter().any(|r| !r.trim().is_empty()), "{map}");
        let mut w = rlml_core::rt::world::World::new_record(&m, 7, None, None).unwrap();
        let id = w.load_map(map).unwrap();
        assert_eq!(w.s.maps[id].label("START").len(), 1, "{map}");
    }
}

#[test]
fn the_same_seed_makes_the_same_world() {
    let m = model();
    let a = preview(&m, "EARTH", 11, &[], None).unwrap().map;
    let b = preview(&m, "EARTH", 11, &[], None).unwrap().map;
    let c = preview(&m, "EARTH", 12, &[], None).unwrap().map;
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(a.len(), 120);
    // the painters' tiles and features are there
    let text = a.join("\n");
    for (glyph, what) in [
        ('≈', "deep sea"),
        ('♠', "spruces"),
        ('♣', "broadleaves"),
        ('∩', "dunes or hills"),
    ] {
        assert!(text.contains(glyph), "no {what}");
    }
}

// how many cells of the map show the glyph
fn glyphs(m: &rlml_core::model::Model, map: &str, set: &[(&str, &str)], glyph: char) -> usize {
    let set: Vec<(String, Value)> = set
        .iter()
        .map(|(k, v)| {
            let v = match v.strip_suffix('%') {
                Some(p) => Value::Percent(p.parse().unwrap()),
                None => Value::Number(v.parse().unwrap()),
            };
            (k.to_string(), v)
        })
        .collect();
    let p = preview(m, map, 7, &set, None).unwrap_or_else(|e| panic!("{map}: {}", e.message));
    p.map.iter().map(|r| r.matches(glyph).count()).sum()
}

#[test]
fn relief_flattens_and_raises_the_terrain() {
    let m = model();
    // woodland hills (∩): none on flat land, more with more relief
    let flat = glyphs(&m, "M6", &[("relief", "0%")], '∩');
    let mid = glyphs(&m, "M6", &[], '∩');
    let steep = glyphs(&m, "M6", &[("relief", "100%")], '∩');
    assert_eq!(flat, 0);
    assert!(mid < steep, "{mid} {steep}");
    // the default is the map without the knob
    assert_eq!(mid, glyphs(&m, "M6", &[("relief", "50%")], '∩'));
    // the islands' mountains grow with relief
    let low = glyphs(&m, "M4", &[("relief", "0%")], '▲');
    let high = glyphs(&m, "M4", &[("relief", "100%")], '▲');
    assert!(low < high, "{low} {high}");
}

#[test]
fn the_painters_knobs_change_the_map() {
    let m = model();
    // more water in the marsh, more lakes in the taiga, more lava in the ashlands
    for (map, knob, glyph) in [
        ("M1", "water", '~'),
        ("M2", "lakes", '~'),
        ("M3", "lava", '≈'),
    ] {
        let none = glyphs(&m, map, &[(knob, "0%")], glyph);
        let full = glyphs(&m, map, &[(knob, "100%")], glyph);
        assert!(none < full, "{map} {knob}: {none} {full}");
    }
    // a warm world has less snow than a cold one
    let cold = glyphs(&m, "EARTH", &[("warmth", "0%")], '°');
    let warm = glyphs(&m, "EARTH", &[("warmth", "100%")], '°');
    assert!(warm < cold, "{warm} {cold}");
}

#[test]
fn the_size_is_a_knob() {
    let m = model();
    let set = |w: i64, h: i64| {
        vec![
            ("width".to_string(), Value::Number(w)),
            ("height".to_string(), Value::Number(h)),
        ]
    };
    let p = preview(&m, "M6", 7, &set(40, 12), None).unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(p.map.len(), 12);
    assert!(p.map.iter().all(|r| r.chars().count() == 40));
    // the default is 64 × 30, and the world is 256 × 120
    assert_eq!(preview(&m, "M6", 7, &[], None).unwrap().map.len(), 30);
    let e = preview(&m, "M6", 7, &set(0, 12), None).err().unwrap();
    assert!(e.message.contains("1–4096"), "{}", e.message);
}

/// Every STD biome generator at its defaults, as ASCII, against
/// `tests/golden/std_biomes.txt`: a change to `lib/std/biomes.rlml` or the
/// kernels that moves a default map shows here. `RLML_UPDATE_GOLDEN=1`
/// writes the file after an intended change.
#[test]
fn the_default_maps_stay_the_same() {
    let m = model();
    let mut out = String::new();
    for map in [
        "EARTH", "M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9", "M10",
    ] {
        for seed in [1, 7] {
            let p = preview(&m, map, seed, &[], None)
                .unwrap_or_else(|e| panic!("{map}: {}", e.message));
            out.push_str(&format!("== {map} seed {seed}\n"));
            for r in &p.map {
                out.push_str(r);
                out.push('\n');
            }
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/std_biomes.txt");
    if std::env::var_os("RLML_UPDATE_GOLDEN").is_some() || !path.exists() {
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    if out != want {
        let at = out
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        let head = out
            .lines()
            .take(at + 1)
            .filter(|l| l.starts_with("=="))
            .last();
        panic!(
            "a default map changed ({}, line {}); run with RLML_UPDATE_GOLDEN=1 if it is meant",
            head.unwrap_or("?"),
            at + 1
        );
    }
}
