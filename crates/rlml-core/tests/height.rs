//! Heights (D 7.5, D 8.2, M 9.3, STD 5, RLML-generointi.md step 5b): tile
//! levels, cells' own heights, the queries, the climb's cost and a stone
//! that rolls downhill.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::run::{Runner, Status};
use rlml_core::rt::value::{CommandValue, Dir, Pos, Value};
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
- start HILLS
- walk STD.MOVE

include lib/std.rlml

settings
- style ascii
- language fi

terrain
- GROUND default
- COVER
- DECAL pass

tiles
- WALL blocks move sight sound height 9
- HILL.1..5 height index
- MOUNTAIN height 8
- ROCKS height 1
- BLOOD height 50
- default blocks none lit

constants
CLIMB_ROW

map HILLS

```
#########
#A123m..#
#.....p.#
#########
```

legend:
- # WALL
- A FLOOR as START
- 1 HILL.1
- 2 HILL.2
- 3 HILL.3 COVER ROCKS
- m MOUNTAIN DECAL BLOOD
- p FLOOR height -3
- . FLOOR

at:
- 7,1 height 2

```roguescript
map RAMP generate RAMP_GEN()

generator RAMP_GEN() size 5x2:
    carve(tiles(), FLOOR)
    set_height(tiles(), by: gradient(east), levels: 0..4)
    tile(pos(0, 0), FLOOR, label: START)

command ROLL() cost 120:
    map.ROUTE = downhill(pos(4, 1), heights())
    map.LEVELS = [heights()[pos(6, 2)], heights()[pos(0, 0)], heights(levels: 0..4)[pos(5, 1)]]
    return true

command FLATTEN() cost 120:
    set_height(pos(6, 2), none)
    set_height(pos(1, 2), 7)
    return true

command GO(m: name) cost 120:
    travel(actor, m, at: START)
    return true
```
"#;

fn model(climb: &str) -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("CLIMB_ROW", climb));
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        !r.has_errors(),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
    m
}

fn start(m: &Model) -> Runner<'_> {
    let mut w = World::new_game(m, 7).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    r
}

fn act(r: &mut Runner, name: &str, args: Vec<(Option<String>, Value)>) {
    let n = r.awaiting().unwrap();
    r.input(
        n,
        &CommandValue {
            name: name.into(),
            args,
        },
    )
    .unwrap();
    assert_eq!(r.run(0).unwrap(), Status::Input);
}

fn at(r: &Runner, x: i32, y: i32) -> i64 {
    let map = r.w.s.map_id("HILLS").unwrap();
    r.w.cell_height(Pos { map, x, y })
}

fn var(r: &Runner, k: &str) -> Value {
    let s = &r.w.s;
    let m = &s.maps[s.map_id("HILLS").unwrap()];
    m.vars.iter().find(|(n, _)| n == k).unwrap().1.clone()
}

#[test]
fn tiles_and_cells_have_heights() {
    let m = model("");
    let r = start(&m);
    assert_eq!(at(&r, 1, 1), 0, "no `height`: 0");
    assert_eq!((at(&r, 2, 1), at(&r, 3, 1)), (1, 2), "the index");
    assert_eq!(at(&r, 4, 1), 4, "HILL.3 and ROCKS on another layer");
    assert_eq!(at(&r, 5, 1), 8, "a `pass` layer adds nothing");
    assert_eq!(at(&r, 0, 0), 9);
    assert_eq!(at(&r, 6, 2), -3, "the legend's own height");
    assert_eq!(at(&r, 7, 1), 2, "the `at:` row's own height");
    assert_eq!(at(&r, -1, 0), 0, "off the map");
}

#[test]
fn a_stone_rolls_down_into_the_pit_and_heights_are_a_field() {
    let m = model("");
    let mut r = start(&m);
    act(&mut r, "ROLL", vec![]);
    let route: Vec<(i32, i32)> = match var(&r, "ROUTE") {
        Value::List(l) => l
            .into_iter()
            .map(|v| match v {
                Value::Pos(p) => (p.x, p.y),
                v => panic!("{v:?}"),
            })
            .collect(),
        v => panic!("{v:?}"),
    };
    assert_eq!(route, [(4, 1), (5, 2), (6, 2)]);
    // -3 … 9 stretched; the levels 0..4 clip the mountain
    assert_eq!(
        var(&r, "LEVELS"),
        Value::List(vec![
            Value::Percent(0),
            Value::Percent(100),
            Value::Percent(100)
        ])
    );
}

#[test]
fn set_height_overrides_and_none_gives_the_tiles_back() {
    let m = model("");
    let mut r = start(&m);
    act(&mut r, "FLATTEN", vec![]);
    assert_eq!(at(&r, 6, 2), 0);
    assert_eq!(at(&r, 1, 2), 7);
    // a save keeps the own heights
    let save = rlml_core::rt::save::Save::read(&r.save().write()).unwrap();
    let loaded = Runner::load(&m, &save).unwrap();
    assert_eq!(at(&loaded, 1, 2), 7);
    assert_eq!(at(&loaded, 7, 1), 2);
    assert_eq!(at(&loaded, 6, 2), 0);
}

#[test]
fn a_generator_paints_heights_from_a_field() {
    let m = model("");
    let mut r = start(&m);
    act(&mut r, "GO", vec![(None, Value::Name("RAMP".into()))]);
    let s = &r.w.s;
    let map = s.map_id("RAMP").unwrap();
    let row: Vec<i64> = (0..5)
        .map(|x| r.w.cell_height(Pos { map, x, y: 1 }))
        .collect();
    assert_eq!(row, [0, 1, 2, 3, 4]);
}

/// The time a step east takes from the start, and back west.
fn step_times(m: &Model) -> (i64, i64) {
    let mut r = start(m);
    let east = vec![(None, Value::Dir(Dir::East))];
    let west = vec![(None, Value::Dir(Dir::West))];
    let t0 = r.w.s.game.time;
    act(&mut r, "STD.MOVE", east);
    let t1 = r.w.s.game.time;
    act(&mut r, "STD.MOVE", west);
    (t1 - t0, r.w.s.game.time - t1)
}

#[test]
fn a_climb_costs_when_the_game_asks_and_going_down_is_free() {
    let (up, down) = step_times(&model(""));
    assert_eq!(up, down, "CLIMB 0: height does not change a step");
    let (up30, down30) = step_times(&model("- override STD.CLIMB 30"));
    assert_eq!(down30, down);
    assert_eq!(up30, up + 30, "one level up");
}

#[test]
fn a_bad_height_is_a_load_error() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (from, to, msg) in [
        (
            "- MOUNTAIN height 8",
            "- MOUNTAIN height high",
            "`height` takes a whole number level or `index`",
        ),
        (
            "- p FLOOR height -3",
            "- p FLOOR height deep",
            "`height` takes a whole number: the cell's own level",
        ),
    ] {
        let mut f = MemFiles::default();
        read_tree(&repo, &repo.join("lib"), &mut f.engine);
        f.game.insert(
            "game.rlml".into(),
            GAME.replace("CLIMB_ROW", "").replace(from, to),
        );
        let (_, r) = rlml_core::check_game(&f, "game.rlml");
        let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
        assert!(errors.iter().any(|e| e.contains(msg)), "{errors:#?}");
    }
}
