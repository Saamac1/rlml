//! Fields and their kernels (RS 8.4, M 6.5.2–6.5.3, RLML-generointi.md
//! step 4): the RS 8.4 marsh, keyed randomness, weighted paths, the shape
//! functions and test vectors in `tests/gen/` (`RLML_UPDATE_GOLDEN=1`
//! writes them).

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::run::{Runner, Status};
use rlml_core::rt::value::{CommandValue, Value};
use rlml_core::rt::world::World;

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

const GAME: &str = r#"game T
- start HOME

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- DEEP blocks move
- BIRCH blocks move
- STAIR.up
- STAIR.down
- GRASS
- WATER
- BOARD
- TRAIL
- default blocks none lit

entity HERO
- blocks move

entity WALKER
- movement mode WALK

entity SWIMMER
- movement through DEEP

map HOME

```
#####
#A..#
#####
```

legend:
- # WALL
- A FLOOR as START
- . FLOOR

```roguescript
map MARSH_DRY generate MARSH(wet: 30%)
map MARSH_WET generate MARSH(wet: 70%)
map SHAPE_MAP generate SHAPES()
map ROUTE_MAP generate ROUTES()

generator MARSH(wet: percent = 55%, trees: percent = 40%) size 64x30:
    wetness = value_noise(scale: 11, octaves: 3)
    relief = value_noise(scale: 4)
    damp = blend(wetness, relief, 25%)
    water = damp.above(lerp(80%, 50%, wet))
    deep = damp.above(lerp(92%, 64%, wet))
    birches = sprinkle(tiles() - water, share: lerp(0%, 85%, trees), density: hump(damp, 12%, 42%), spaced: true)
    start = edge(west).choose()
    exit = edge(east).choose()
    trail = path(start, exit, cost: max(field_of(water, 40%), field_of(birches, 50%)), avoid: deep)
    carve(tiles(), GRASS.1..3, by: relief)
    carve(water, WATER.1..3, by: damp)
    carve(deep, DEEP)
    carve(birches, BIRCH)
    carve(trail and water, BOARD)
    carve(trail - water, TRAIL)
    tile(start, STAIR.up, label: START)
    tile(exit, STAIR.down, label: GOAL)
    map.WET = wetness.above(50%)
    map.RELIEF = relief.below(40%)
    map.WATER = water
    map.TRAIL = trail
    map.BIRCHES = birches
    map.LEFT = sprinkle(tiles(), share: 30%, key: "left")

generator SHAPES() size 12x8:
    carve(tiles(), FLOOR)
    g = gradient(east)
    map.G0 = g[pos(0, 3)]
    map.G11 = g[pos(11, 3)]
    map.G4 = g[pos(4, 0)]
    island = rect(pos(1, 1), 3, 2) or rect(pos(7, 4), 4, 3) or pos(10, 0)
    map.PARTS = components(island)
    near_island = gradient(from: rect(pos(7, 4), 4, 3), radius: 4)
    map.N0 = near_island[pos(8, 5)]
    map.N2 = near_island[pos(5, 5)]
    map.N9 = near_island[pos(0, 0)]
    ring = gradient(from: pos(5, 4), radius: 4, euclid: true)
    map.E = ring[pos(8, 7)]
    map.E3 = ring[pos(8, 4)]
    map.Q = quantile(g, tiles(), 90%)
    map.QNONE = quantile(g, tiles() - tiles(), 50%)
    n = normalize(g, in: rect(pos(3, 0), 6, 1))
    map.NLO = n[pos(3, 0)]
    map.NHI = n[pos(8, 0)]
    map.NOFF = n[pos(11, 0)]
    c = curve(g, 20%, 80%)
    map.C = [c[pos(1, 0)], c[pos(6, 0)], c[pos(10, 0)]]
    hm = hump(g, 40%, 60%, width: 20%)
    map.H = [hm[pos(0, 0)], hm[pos(3, 0)], hm[pos(5, 0)], hm[pos(9, 0)]]
    map.MID = g.between(40%, 60%)
    map.INV = invert(g)[pos(0, 0)]
    map.B = blend(g, invert(g), 50%)[pos(0, 0)]
    map.FO = field_of(island, 30%)[pos(1, 1)]
    map.BOUNDS = bounds(island)
    map.DOWN = downhill(pos(10, 2), g, until: rect(pos(2, 0), 1, 8))
    map.CELLS = cells(4, key: "saaret")
    map.L = [lerp(10, 20, 25%), lerp(0, -1, 50%)]
    map.LP = lerp(80%, 50%, 55%)
    map.RIVER = river(1, width: 2..2, wander: 0%, key: "joki")
    tile(pos(0, 0), FLOOR, label: START)

generator ROUTES() size 9x5:
    carve(tiles(), FLOOR)
    carve(rect(pos(4, 0), 1, 4), WALL)
    carve(rect(pos(2, 2), 1, 3), DEEP)
    map.P = passable()
    map.WALK = reach(from: pos(0, 0), for: WALKER)
    map.SWIM = passable(for: SWIMMER)
    map.ROUTE = path(pos(0, 4), pos(8, 4))
    map.AROUND = path(pos(0, 4), pos(8, 4), avoid: rect(pos(5, 1), 3, 3))
    map.CHEAP = path(pos(0, 4), pos(8, 4), cost: field_of(rect(pos(5, 1), 3, 3), 100%))
    tile(pos(0, 0), FLOOR, label: START)

command GO(m: name) cost 120:
    travel(actor, m, at: START)
    return true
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

fn generated<'m>(m: &'m Model, map: &str, seed: u64) -> Runner<'m> {
    let mut w = World::new_game(m, seed).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    let n = r.awaiting().unwrap();
    r.input(
        n,
        &CommandValue {
            name: "GO".into(),
            args: vec![(None, Value::Name(map.into()))],
        },
    )
    .unwrap();
    r.run(0).unwrap();
    r
}

fn var(r: &Runner, map: &str, k: &str) -> Value {
    let s = &r.w.s;
    let m = &s.maps[s.map_id(map).unwrap()];
    m.vars
        .iter()
        .find(|(n, _)| n == k)
        .unwrap_or_else(|| panic!("no {k}"))
        .1
        .clone()
}

fn cells(v: &Value) -> Vec<(i32, i32)> {
    match v {
        Value::Area(a) => a.cells().iter().map(|c| (c.x, c.y)).collect(),
        Value::List(l) => l
            .iter()
            .map(|p| match p {
                Value::Pos(c) => (c.x, c.y),
                v => panic!("not a pos: {v:?}"),
            })
            .collect(),
        Value::None => vec![],
        v => panic!("not an area: {v:?}"),
    }
}

fn pct(v: Value) -> i64 {
    match v {
        Value::Percent(p) => p,
        v => panic!("not a percent: {v:?}"),
    }
}

fn picture(r: &Runner, map: &str) -> String {
    let s = &r.w.s;
    let m = &s.maps[s.map_id(map).unwrap()];
    let mut out = String::new();
    for y in 0..m.height {
        for x in 0..m.width {
            out.push(match m.tile(0, x, y).unwrap_or("") {
                "GRASS.1" => ',',
                "GRASS.2" => '.',
                "GRASS.3" => '"',
                "WATER.1" => '~',
                "WATER.2" => '=',
                "WATER.3" => '≈',
                "DEEP" => '#',
                "BIRCH" => 'T',
                "BOARD" => '_',
                "TRAIL" => ':',
                "STAIR.up" => '<',
                "STAIR.down" => '>',
                t => panic!("tile {t}"),
            });
        }
        out.push('\n');
    }
    out
}

/// Compares with, or writes, a test vector in `tests/gen/`.
fn vector(name: &str, text: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/gen");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    if std::env::var("RLML_UPDATE_GOLDEN").is_ok() || !path.exists() {
        std::fs::write(&path, text).unwrap();
    }
    assert_eq!(text, std::fs::read_to_string(&path).unwrap(), "{name}");
}

#[test]
fn the_marsh_is_painted_from_its_fields() {
    let m = model();
    let r = generated(&m, "MARSH_DRY", 7);
    let pic = picture(&r, "MARSH_DRY");
    // the water is deep in a dry marsh: its damp is above 71 %, the top index
    for c in [',', '.', '"', '≈', 'T', ':', '<', '>'] {
        assert!(pic.contains(c), "no {c}:\n{pic}");
    }
    // the trail runs from the stairs up to the stairs down, around the deep
    let trail = cells(&var(&r, "MARSH_DRY", "TRAIL"));
    assert_eq!(trail.last().map(|p| p.0), Some(63));
    vector("marsh_dry_7.txt", &pic);
    let r = generated(&m, "MARSH_WET", 7);
    vector("marsh_wet_7.txt", &picture(&r, "MARSH_WET"));
}

#[test]
fn a_knob_does_not_stir_the_other_layers() {
    let m = model();
    let dry = generated(&m, "MARSH_DRY", 7);
    let wet = generated(&m, "MARSH_WET", 7);
    for k in ["WET", "RELIEF", "LEFT"] {
        assert_eq!(var(&dry, "MARSH_DRY", k), var(&wet, "MARSH_WET", k), "{k}");
    }
    assert!(
        cells(&var(&dry, "MARSH_DRY", "WATER")).len()
            < cells(&var(&wet, "MARSH_WET", "WATER")).len()
    );
    // another seed, another marsh
    let other = generated(&m, "MARSH_DRY", 8);
    assert_ne!(
        var(&dry, "MARSH_DRY", "WET"),
        var(&other, "MARSH_DRY", "WET")
    );
}

#[test]
fn the_shapes_and_curves() {
    let m = model();
    let r = generated(&m, "SHAPE_MAP", 7);
    let v = |k: &str| var(&r, "SHAPE_MAP", k);
    assert_eq!((pct(v("G0")), pct(v("G11")), pct(v("G4"))), (0, 100, 36));
    let Value::List(parts) = v("PARTS") else {
        panic!()
    };
    let sizes: Vec<usize> = parts.iter().map(|p| cells(p).len()).collect();
    assert_eq!(sizes, [12, 6, 1], "largest first");
    assert_eq!((pct(v("N0")), pct(v("N2")), pct(v("N9"))), (100, 50, 0));
    assert_eq!(pct(v("E")), 0, "euclidean distance ⌊√18⌋ = 4 of radius 4");
    assert_eq!(pct(v("E3")), 25, "distance 3 of radius 4");
    assert_eq!(pct(v("Q")), 91);
    assert_eq!(v("QNONE"), Value::None);
    assert_eq!(
        (pct(v("NLO")), pct(v("NHI")), pct(v("NOFF"))),
        (0, 100, 100)
    );
    let list = |k: &str| match v(k) {
        Value::List(l) => l.into_iter().map(pct).collect::<Vec<_>>(),
        v => panic!("{v:?}"),
    };
    assert_eq!(list("C"), [0, 61, 100]);
    assert_eq!(list("H"), [0, 30, 100, 0]);
    assert_eq!(
        cells(&v("MID"))
            .iter()
            .map(|p| p.0)
            .collect::<std::collections::BTreeSet<_>>(),
        [5, 6].into()
    );
    assert_eq!((pct(v("INV")), pct(v("B")), pct(v("FO"))), (100, 50, 30));
    assert_eq!(cells(&v("BOUNDS")).len(), 10 * 7);
    let down = cells(&v("DOWN"));
    assert_eq!(down.first(), Some(&(10, 2)));
    assert_eq!(down.last().map(|p| p.0), Some(2), "{down:?}");
    assert_eq!(
        match v("L") {
            Value::List(l) => l,
            _ => panic!(),
        },
        [Value::Number(13), Value::Number(-1)]
    );
    assert_eq!(v("LP"), Value::Percent(64));
    // the shape vector: cells and river
    let text = format!(
        "cells {:?}\nriver {:?}\n",
        cells(&v("CELLS")),
        cells(&v("RIVER"))
    );
    vector("shapes_7.txt", &text);
    let river = cells(&v("RIVER"));
    assert_eq!(river.len(), 16, "two cells a row: {river:?}");
}

#[test]
fn passable_reach_and_weighted_paths() {
    let m = model();
    let r = generated(&m, "ROUTE_MAP", 7);
    let v = |k: &str| cells(&var(&r, "ROUTE_MAP", k));
    assert_eq!(v("P").len(), 45 - 4 - 3);
    assert!(!v("P").contains(&(4, 0)) && !v("P").contains(&(2, 3)));
    // the walker goes round the wall's end at y = 4
    assert_eq!(v("WALK").len(), 45 - 4 - 3);
    assert!(v("SWIM").contains(&(2, 3)), "through the deep");
    // round the deep above, under the wall's end, and a tie goes up
    let route = v("ROUTE");
    assert_eq!(
        route,
        [
            (1, 3),
            (1, 2),
            (2, 1),
            (3, 2),
            (3, 3),
            (4, 4),
            (5, 3),
            (6, 2),
            (7, 3),
            (8, 4)
        ]
    );
    let row = [(5, 4), (6, 4), (7, 4), (8, 4)];
    assert_eq!(v("AROUND")[6..], row, "the avoided cells are closed");
    assert_eq!(v("CHEAP")[6..], row, "the costly cells are left");
}

#[test]
fn a_field_is_not_kept_in_a_map_variable() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert(
        "game.rlml".into(),
        GAME.replace("    map.WET = wetness.above(50%)", "    map.WET = wetness"),
    );
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    if r.has_errors() {
        return;
    }
    let mut w = World::new_game(&m, 7).unwrap();
    w.begin().unwrap();
    let mut run = Runner::new(w);
    run.run(0).unwrap();
    let n = run.awaiting().unwrap();
    let e = run
        .input(
            n,
            &CommandValue {
                name: "GO".into(),
                args: vec![(None, Value::Name("MARSH_DRY".into()))],
            },
        )
        .and_then(|_| run.run(0).map(|_| true))
        .unwrap_err();
    assert!(e.contains("a field is a generation value"), "{e}");
}

#[test]
fn a_breakpoint_in_a_generator_shows_fields_and_areas_as_pictures() {
    use rlml_core::rt::debug::{Debugger, Step};
    use std::sync::{Arc, Mutex};
    let m = model();
    let line = GAME
        .lines()
        .position(|l| l == "    map.PARTS = components(island)")
        .unwrap()
        + 1;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    let mut d = Debugger::new(Box::new(move |_, stop| {
        kept.lock().unwrap().push(stop.clone());
        Step::Continue
    }));
    d.add(&m, &format!("game.rlml:{line}")).unwrap();
    let mut w = World::new_game(&m, 7).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    r.run(0).unwrap();
    r.w.debug = Some(d.shared());
    let n = r.awaiting().unwrap();
    r.input(
        n,
        &CommandValue {
            name: "GO".into(),
            args: vec![(None, Value::Name("SHAPE_MAP".into()))],
        },
    )
    .unwrap();
    r.run(0).unwrap();
    let stops = seen.lock().unwrap().clone();
    assert_eq!(stops.len(), 1);
    let pic = |n: &str| {
        stops[0]
            .pictures
            .iter()
            .find(|(k, _)| k == n)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_else(|| panic!("no picture of {n}: {:?}", stops[0].pictures))
    };
    // the gradient east: digits rise from 0 to 9 along each row
    assert!(
        pic("g")
            .iter()
            .all(|r| r.starts_with('0') && r.ends_with('9') && r.len() == 12)
    );
    // the island's cells are `#`
    let island = pic("island");
    assert_eq!(&island[1][1..4], "###");
    assert_eq!(island[0].chars().nth(10), Some('#'));
    assert_eq!(island.len(), 8);
}
