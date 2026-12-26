//! Attempts and conditions (RS 8.5, M 6.5.1, RLML-generointi.md step 5):
//! `require` rejects an attempt without a trace, `prefer` scores it,
//! `best`, `else best` and `else MAP` choose, and the error lists the
//! failures.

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
- MADE

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- default blocks none lit

entity HERO
- blocks move

entity RAT
- blocks move

entity WALKER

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

map SAFE

```
###
#A#
###
```

legend:
- # WALL
- A FLOOR as START

```roguescript
component MADE(rats: number = 0)

map EVEN generate EVEN_ROLL()
map BEST_EFFORT generate HOPELESS()
map NEVER generate NEVER_GEN()
map BACKUP transient generate FALLS_BACK()
map TOP generate TOP_SCORE()
map RATS generate RAT_HOLE()
map CAVE generate CHECKED_CAVE()

fn ROOM():
    carve(tiles(), FLOOR)
    tile(pos(0, 0), FLOOR, label: START)

generator EVEN_ROLL() size 4x3 attempts 30:
    ROOM()
    map.X = choose(1..100)
    require map.X % 2 == 0

generator HOPELESS() size 4x3 attempts 6 else best:
    ROOM()
    map.X = choose(1..100)
    require map.X > 20
    require map.X > 1000

generator NEVER_GEN() size 4x3 attempts 3:
    ROOM()
    require true
    require false

generator FALLS_BACK() size 4x3 attempts 2 else SAFE:
    ROOM()
    require false

generator TOP_SCORE() size 4x3 attempts 12 best 12:
    ROOM()
    map.X = choose(1..3)
    prefer map.X

generator RAT_HOLE() size 4x3 attempts 30:
    ROOM()
    spawn(RAT, at: pos(2, 1))
    map.X = choose(1..4)
    require map.X == 4

generator CHECKED_CAVE() size 40x20 attempts 20:
    carve(tiles(), WALL)
    scatter_tiles(FLOOR, 45%)
    repeat 4:
        smooth(floor: FLOOR, wall: WALL)
    connect(floor: FLOOR)
    entry = at(FLOOR).choose()
    tile(entry, FLOOR, label: START)
    far = at(FLOOR) - near(entry, 15)
    require far.count > 0
    goal = far.choose()
    tile(goal, FLOOR, label: GOAL)
    require STD.REACHABLE(label(START), label(GOAL), mover: WALKER)
    require STD.TILE_SHARE(at(FLOOR), min: 30%, max: 70%)
    prefer STD.PATH_LENGTH(label(START), label(GOAL))

on created(e) when e has no seat and e.kind == RAT:
    game.MADE.rats += 1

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

fn start(m: &Model, seed: u64) -> Runner<'_> {
    let mut w = World::new_game(m, seed).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    r
}

fn go(r: &mut Runner, map: &str) -> Result<(), String> {
    let n = r.awaiting().unwrap();
    r.input(
        n,
        &CommandValue {
            name: "GO".into(),
            args: vec![(None, Value::Name(map.into()))],
        },
    )?;
    r.run(0).map(|_| ())
}

fn x(r: &Runner, map: &str) -> i64 {
    let s = &r.w.s;
    let m = &s.maps[s.map_id(map).unwrap()];
    m.vars
        .iter()
        .find(|(n, _)| n == "X")
        .and_then(|(_, v)| v.as_number())
        .unwrap()
}

#[test]
fn a_rejected_attempt_is_tried_again_the_same_way() {
    let m = model();
    let mut seen = vec![];
    for seed in [7, 7, 8, 9] {
        let mut r = start(&m, seed);
        go(&mut r, "EVEN").unwrap();
        assert_eq!(x(&r, "EVEN") % 2, 0);
        seen.push(x(&r, "EVEN"));
    }
    assert_eq!(seen[0], seen[1], "the same seed, the same attempt");
}

#[test]
fn else_best_takes_the_attempt_that_got_furthest() {
    let m = model();
    let mut r = start(&m, 7);
    go(&mut r, "BEST_EFFORT").unwrap();
    assert!(x(&r, "BEST_EFFORT") > 20, "it passed the first `require`");
}

#[test]
fn without_a_fallback_the_error_lists_the_failures() {
    let m = model();
    let mut r = start(&m, 7);
    let e = go(&mut r, "NEVER").unwrap_err();
    assert!(
        e.contains("generator `NEVER_GEN` rejected all 3 attempts: line ") && e.contains(": 3/3"),
        "{e}"
    );
}

#[test]
fn else_map_loads_the_drawn_map_in_its_place() {
    let m = model();
    let mut r = start(&m, 7);
    go(&mut r, "BACKUP").unwrap();
    let s = &r.w.s;
    let id = s.map_id("BACKUP").unwrap();
    let map = &s.maps[id];
    assert_eq!((map.width, map.height), (3, 3), "SAFE's drawing");
    assert!(map.transient, "the generated map's line");
    assert_eq!(
        s.at(s.player.unwrap()).map(|p| (p.map, p.x, p.y)),
        Some((id, 1, 1))
    );
}

#[test]
fn best_keeps_the_highest_score() {
    let m = model();
    for seed in [7, 8, 9] {
        let mut r = start(&m, seed);
        go(&mut r, "TOP").unwrap();
        assert_eq!(x(&r, "TOP"), 3, "seed {seed}");
    }
}

#[test]
fn a_rejected_attempt_leaves_no_entities_and_no_events() {
    let m = model();
    let mut r = start(&m, 7);
    go(&mut r, "RATS").unwrap();
    let s = &r.w.s;
    let rats = (0..s.entities.len())
        .filter(|&e| s.get(e).alive && s.get(e).kind == "RAT")
        .count();
    assert_eq!(rats, 1);
    let made = s
        .game
        .components
        .iter()
        .find(|c| c.name == "MADE")
        .and_then(|c| c.get("rats"))
        .and_then(|v| v.as_number());
    assert_eq!(made, Some(1), "one `created` event, after the choice");
}

#[test]
fn the_std_conditions_check_a_cave() {
    let m = model();
    let mut r = start(&m, 7);
    go(&mut r, "CAVE").unwrap();
    let s = &r.w.s;
    let map = &s.maps[s.map_id("CAVE").unwrap()];
    assert_eq!(map.label("START").len(), 1);
    assert_eq!(map.label("GOAL").len(), 1);
}
