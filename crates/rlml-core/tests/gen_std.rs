//! The generation kernels and primitives (RLML-generointi.md steps 2–3):
//! the RS 8.1 `CAVE` example on the engine's kernels (`scatter_tiles`,
//! `smooth`, `rooms`, `connect`, `place`) gives the same map as the STD
//! 10.2 code that describes them (`REF_*` here) on the primitives (`rect`,
//! `region`, `footprint`, `stamp`, `scatter`). The map is also a golden
//! file; `RLML_UPDATE_GOLDEN=1` writes it.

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

pub const GAME: &str = r#"game T
- start HOME

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- STAIR.up
- STAIR.down
- default blocks none lit

entity HERO
- blocks move

entity RAT
- blocks move

entity GOLD

entity LEVER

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

prefab VAULT

```
#####
#.$.#
#####
```

legend:
- # WALL
- . FLOOR as local VAULT_DOOR
- $ FLOOR with GOLD

prefab POOL size 3x2

```
 ~
~~~
```

legend:
- ~ WATER

```roguescript
map CAVE_1 generate CAVE(depth: 1)
map CAVE_3 generate CAVE(depth: 3)
map REF_1 generate REF_CAVE(depth: 1)
map REF_3 generate REF_CAVE(depth: 3)
map PRINTED generate PRINTS()

generator CAVE(depth: number) size 40x20:
    map.DEPTH = depth
    carve(tiles(), WALL)
    scatter_tiles(FLOOR, 45%)
    repeat 4:
        smooth(floor: FLOOR, wall: WALL)
    for room in rooms(count: 6..10, width: 4..9, height: 4..7):
        carve(room, FLOOR)
    if depth >= 3:
        map.VAULT = place(VAULT, area: at(WALL))
    connect(floor: FLOOR)
    entry = at(FLOOR).choose()
    tile(entry, STAIR.up, label: START)
    far = at(FLOOR) - near(entry, 10)
    stairs = far.choose()
    tile(stairs, STAIR.down, label: STAIRS_DOWN)
    scatter(RAT, count: 5..8, in: at(FLOOR) - near(label(START), 10))

generator REF_CAVE(depth: number) size 40x20:
    map.DEPTH = depth
    carve(tiles(), WALL)
    REF_SCATTER_TILES(FLOOR, 45%)
    repeat 4:
        REF_SMOOTH(floor: FLOOR, wall: WALL)
    for room in REF_ROOMS(count: 6..10, width: 4..9, height: 4..7):
        carve(room, FLOOR)
    if depth >= 3:
        map.VAULT = REF_PLACE(VAULT, area: at(WALL))
    REF_CONNECT(floor: FLOOR)
    entry = at(FLOOR).choose()
    tile(entry, STAIR.up, label: START)
    far = at(FLOOR) - near(entry, 10)
    stairs = far.choose()
    tile(stairs, STAIR.down, label: STAIRS_DOWN)
    scatter(RAT, count: 5..8, in: at(FLOOR) - near(label(START), 10))

generator PRINTS() size 12x6:
    carve(tiles(), FLOOR)
    map.R = rect(pos(1, 1), 3, 2)
    map.R2 = rect(pos(1, 1), 2x2)
    map.E = edge(east)
    carve(rect(pos(5, 0), 1, 6), WALL)
    map.LEFT = region(pos(0, 0), of: at(FLOOR))
    map.F = footprint(POOL, at: pos(8, 3))
    map.OFF = footprint(POOL, at: pos(10, 4))
    stamp(POOL, at: pos(8, 3))
    stamp(VAULT, at: pos(0, 3))
    stamp(VAULT, at: pos(6, 0))
    map.RATS = scatter(RAT, count: 4, in: rect(pos(6, 4), 2, 1))
    tile(pos(1, 1), FLOOR, label: START)

fn REF_SCATTER_TILES(t: name, share: percent, area: area = tiles()):
    for p in area:
        if chance(share):
            carve(p, t)

query REF_FLOOR_AROUND(p: pos, floor: name) -> number:
    return ((near(p, 1) - p) and at(floor)).count

fn REF_SMOOTH(floor: name, wall: name, area: area = tiles()):
    cells = area and (at(floor) or at(wall))
    grow = cells where REF_FLOOR_AROUND(it, floor) <= 3
    shrink = cells where REF_FLOOR_AROUND(it, floor) >= 5
    carve(grow, wall)
    carve(shrink, floor)

fn REF_ROOMS(count: range, width: range, height: range, area: area = tiles()) -> list area:
    rooms = []
    taken = area - area
    want = choose(count)
    tries = 0
    while rooms.count < want:
        tries += 1
        if tries > want * 20:
            break
        room = rect(area.choose(), choose(width), choose(height))
        if (room - area).count == 0 and (near(room, 1) and taken).count == 0:
            rooms += room
            taken = taken or room
    return rooms

fn REF_CONNECT(floor: name, with: name = floor):
    cells = at(floor)
    if cells.count == 0:
        return
    joined = region(cells.first, of: at(floor) or at(with))
    for p in cells:
        if not p in joined:
            goal = nearest(joined, p)
            bend = pos(goal.x, p.y)
            carve(line(p, bend) or line(bend, goal), with)
            joined = region(goal, of: at(floor) or at(with))

query REF_FITS(p: name, spot: pos, area: area) -> bool:
    shape = footprint(p, at: spot)
    if shape == none:
        return false
    return (shape - area).count == 0

fn REF_PLACE(p: name, area: area = tiles()) -> area:
    spots = area where REF_FITS(p, it, area)
    if spots.count == 0:
        return none
    spot = spots.choose()
    stamp(p, at: spot)
    return footprint(p, at: spot)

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

/// The map as text: tiles, then entities and labels.
pub fn picture(r: &Runner, map: &str) -> String {
    let s = &r.w.s;
    let id = s.map_id(map).unwrap();
    let m = &s.maps[id];
    let mut out = String::new();
    for y in 0..m.height {
        for x in 0..m.width {
            let e = s
                .entities_on(id)
                .into_iter()
                .find(|&e| s.at(e).is_some_and(|p| (p.x, p.y) == (x, y)));
            out.push(match (e.map(|e| s.get(e).kind.as_str()), m.tile(0, x, y)) {
                (Some("RAT"), _) => 'r',
                (Some("GOLD"), _) => '$',
                (Some("HERO"), _) => '@',
                (_, Some("WALL")) => '#',
                (_, Some("FLOOR")) => '.',
                (_, Some("WATER")) => '~',
                (_, Some("STAIR.up")) => '<',
                (_, Some("STAIR.down")) => '>',
                (_, None) => ' ',
                _ => '?',
            });
        }
        out.push('\n');
    }
    for (l, cells) in &m.labels {
        out.push_str(&format!("{l} {cells:?}\n"));
    }
    out
}

fn var(r: &Runner, map: &str, k: &str) -> Value {
    let s = &r.w.s;
    let m = &s.maps[s.map_id(map).unwrap()];
    m.vars.iter().find(|(n, _)| n == k).unwrap().1.clone()
}

fn cells(v: &Value) -> Vec<(i32, i32)> {
    match v {
        Value::Area(a) => a.cells().iter().map(|c| (c.x, c.y)).collect(),
        Value::None => vec![],
        v => panic!("not an area: {v:?}"),
    }
}

#[test]
fn the_primitives_print_and_scatter() {
    let m = model();
    let r = generated(&m, "PRINTED", 7);
    assert_eq!(
        cells(&var(&r, "PRINTED", "R")),
        [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (3, 2)]
    );
    assert_eq!(
        cells(&var(&r, "PRINTED", "R2")),
        [(1, 1), (2, 1), (1, 2), (2, 2)]
    );
    assert_eq!(
        cells(&var(&r, "PRINTED", "E")),
        (0..6).map(|y| (11, y)).collect::<Vec<_>>()
    );
    // the wall at x = 5 splits the floor: the region is the left part
    let left = cells(&var(&r, "PRINTED", "LEFT"));
    assert_eq!(left.len(), 5 * 6);
    assert!(left.iter().all(|&(x, _)| x < 5));
    // the pool's drawn cells, its blank corners left out; off the map, none
    assert_eq!(
        cells(&var(&r, "PRINTED", "F")),
        [(9, 3), (8, 4), (9, 4), (10, 4)]
    );
    assert_eq!(var(&r, "PRINTED", "OFF"), Value::None);
    let pic = picture(&r, "PRINTED");
    let rows: Vec<&str> = pic.lines().collect();
    assert_eq!(
        &rows[3][8..11],
        ".~.",
        "the blank cell keeps the floor below:\n{pic}"
    );
    assert_eq!(&rows[4][8..11], "~~~");
    // two vaults: their local labels numbered, gold spawned
    assert_eq!(&rows[4][0..5], "#.$.#", "{pic}");
    assert!(pic.contains("VAULT_DOOR.1 [(1, 4), (3, 4)]"), "{pic}");
    assert!(pic.contains("VAULT_DOOR.2 [(7, 1), (9, 1)]"), "{pic}");
    // scatter: two cells for four rats, one rat a cell, the rest left out
    let Value::Collection(rats) = var(&r, "PRINTED", "RATS") else {
        panic!()
    };
    assert_eq!(rats.len(), 2);
    assert!(
        r.w.warnings
            .iter()
            .any(|w| w.contains("`scatter` ran out of cells: 2 of 4"))
    );
}

fn connected(pic: &str) -> bool {
    let grid: Vec<Vec<char>> = pic
        .lines()
        .take_while(|l| l.chars().all(|c| "#.<>r$@".contains(c)))
        .map(|l| l.chars().collect())
        .collect();
    let open = |x: usize, y: usize| grid[y][x] != '#';
    let all: Vec<(usize, usize)> = (0..grid.len())
        .flat_map(|y| (0..grid[y].len()).map(move |x| (x, y)))
        .filter(|&(x, y)| open(x, y))
        .collect();
    let mut seen = std::collections::HashSet::from([all[0]]);
    let mut todo = vec![all[0]];
    while let Some((x, y)) = todo.pop() {
        for (dx, dy) in [(0i32, -1i32), (1, 0), (0, 1), (-1, 0)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if ny >= 0 && (ny as usize) < grid.len() && nx >= 0 && (nx as usize) < grid[0].len() {
                let n = (nx as usize, ny as usize);
                if open(n.0, n.1) && seen.insert(n) {
                    todo.push(n);
                }
            }
        }
    }
    seen.len() == all.len()
}

#[test]
fn the_std_cave_is_connected_and_golden() {
    let m = model();
    let mut out = String::new();
    for (map, seed) in [("CAVE_1", 7), ("CAVE_3", 7), ("CAVE_3", 11)] {
        let r = generated(&m, map, seed);
        let pic = picture(&r, map);
        assert!(connected(&pic), "{map} {seed}:\n{pic}");
        assert!(
            pic.contains('<') && pic.contains('>') && pic.contains('r'),
            "{pic}"
        );
        if map == "CAVE_3" {
            assert!(cells(&var(&r, map, "VAULT")).len() == 15, "{pic}");
        }
        out.push_str(&format!("== {map} seed {seed}\n{pic}"));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/gen_cave.txt");
    if std::env::var("RLML_UPDATE_GOLDEN").is_ok() || !path.exists() {
        std::fs::write(&path, &out).unwrap();
    }
    assert_eq!(out, std::fs::read_to_string(&path).unwrap());
}

#[test]
fn the_kernels_draw_as_the_std_code() {
    let m = model();
    for seed in [2, 12] {
        for (k, r) in [("CAVE_1", "REF_1"), ("CAVE_3", "REF_3")] {
            let a = picture(&generated(&m, k, seed), k);
            let b = picture(&generated(&m, r, seed), r);
            assert_eq!(a, b, "{k} {seed}");
        }
    }
}

#[test]
fn the_old_std_names_point_to_the_kernels() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = GAME.replace(
        "    repeat 4:\n        smooth(floor: FLOOR, wall: WALL)",
        "    repeat 4:\n        STD.SMOOTH(floor: FLOOR, wall: WALL)",
    );
    f.game.insert("game.rlml".into(), game);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(
        errors
            .iter()
            .any(|e| e
                .contains("`STD.SMOOTH` is no longer in STD; it is the engine kernel `smooth`")),
        "{errors:#?}"
    );
}

/// The 80×40 `CAVE` timed with the kernels and with the STD code
/// (RLML-generointi.md step 3): `cargo test --release -p rlml-core --test
/// gen_std -- --ignored --nocapture`.
#[test]
#[ignore]
fn measure_an_80x40_cave() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("size 40x20", "size 80x40"));
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(!r.has_errors());
    for map in ["CAVE_3", "REF_3"] {
        let t = std::time::Instant::now();
        for seed in 1..=5 {
            generated(&m, map, seed);
        }
        println!("{map}: {:?} a map", t.elapsed() / 5);
    }
}
