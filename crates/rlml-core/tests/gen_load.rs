//! Generated maps load (RS 8.1–8.2, M 6.5, RLML-generointi.md step 1):
//! the generator runs on an empty map with a stream of its own, writes only
//! its map, and a `transient` map is made again on the next arrival.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::run::{Runner, Status};
use rlml_core::rt::value::CommandValue;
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
- start START_MAP
- DEPTH

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- STAIR.up
- default blocks none lit

entity HERO
- blocks move

entity RAT
- blocks move
- HP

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
component DEPTH(now: number = 1)

map LEVEL transient generate ROOM(w: 2)
map KEYED transient generate KEYED_ROOM()
map BAD_GAME generate WRITES_GAME()
map BAD_TRAVEL generate TRAVELS()
map NO_START generate NO_LABEL()

generator ROOM(w: number = 1) size 9x5:
    map.W = w
    map.DEPTH = game.DEPTH.now
    carve(tiles(), WALL)
    carve(near(pos(2, 2), 1) or near(pos(5, 2), w), FLOOR)
    tile(at(FLOOR), STAIR.up, label: START)
    rat = spawn(RAT, at: at(FLOOR) - label(START))
    rat.HP.now = 3

generator KEYED_ROOM() size 9x5 seed key(game.DEPTH.now, "huone"):
    carve(tiles(), WALL)
    carve(near(pos(4, 2), 3), FLOOR)
    tile(at(FLOOR), STAIR.up, label: START)

generator WRITES_GAME() size 3x3:
    carve(tiles(), FLOOR)
    tile(tiles(), FLOOR, label: START)
    game.DEPTH.now = 5

generator TRAVELS() size 3x3:
    carve(tiles(), FLOOR)
    tile(tiles(), FLOOR, label: START)
    travel(player, HOME)

generator NO_LABEL() size 3x3:
    carve(tiles(), FLOOR)

component HP(now: number = 1)

command GO(m: name) cost 120:
    travel(actor, m, at: START)
    return true

command DEEPER() cost 120:
    game.DEPTH.now += 1
    return true

command BURN() cost 120:
    x = chance(50%)
    return true
```
"#;

fn model(start: &str) -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("START_MAP", start));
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

fn act(
    r: &mut Runner,
    name: &str,
    args: Vec<(Option<String>, rlml_core::rt::value::Value)>,
) -> Result<(), String> {
    assert_eq!(r.run(0)?, Status::Input);
    let n = r.awaiting().unwrap();
    r.input(
        n,
        &CommandValue {
            name: name.into(),
            args,
        },
    )?;
    r.run(0).map(|_| ())
}

fn go(r: &mut Runner, map: &str) -> Result<(), String> {
    act(
        r,
        "GO",
        vec![(None, rlml_core::rt::value::Value::Name(map.into()))],
    )
}

/// The map's tiles as text, and its labels.
fn picture(r: &Runner, map: &str) -> String {
    let s = &r.w.s;
    let m = &s.maps[s.map_id(map).unwrap()];
    let mut out = String::new();
    for y in 0..m.height {
        for x in 0..m.width {
            out.push(match m.tile(0, x, y) {
                Some("WALL") => '#',
                Some("FLOOR") => '.',
                Some("STAIR.up") => '<',
                _ => '?',
            });
        }
        out.push('\n');
    }
    for e in s.entities_on(s.map_id(map).unwrap()) {
        let p = s.at(e).unwrap();
        out.push_str(&format!("{} {},{}\n", s.get(e).kind, p.x, p.y));
    }
    out
}

#[test]
fn a_generator_makes_its_map_and_the_traveller_arrives() {
    let m = model("HOME");
    let mut r = start(&m, 7);
    go(&mut r, "LEVEL").unwrap();
    let s = &r.w.s;
    let id = s.map_id("LEVEL").unwrap();
    let map = &s.maps[id];
    assert_eq!((map.width, map.height), (9, 5));
    assert!(map.transient && !map.tracking);
    assert_eq!(map.tile(0, 0, 0), Some("WALL"));
    let start = map.label("START");
    assert_eq!(start.len(), 1);
    assert_eq!(map.tile(0, start[0].0, start[0].1), Some("STAIR.up"));
    let hero = s.player.unwrap();
    assert_eq!(
        s.at(hero).map(|p| (p.map, p.x, p.y)),
        Some((id, start[0].0, start[0].1))
    );
    // the parameter, `game` read, and the rat it spawned and wrote
    let var = |k: &str| {
        map.vars
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(var("W").and_then(|v| v.as_number()), Some(2));
    assert_eq!(var("DEPTH").and_then(|v| v.as_number()), Some(1));
    let rat = s
        .entities_on(id)
        .into_iter()
        .find(|&e| s.get(e).kind == "RAT")
        .unwrap();
    assert_eq!(
        s.get(rat)
            .get("HP")
            .and_then(|c| c.get("now"))
            .and_then(|v| v.as_number()),
        Some(3)
    );
}

#[test]
fn a_generated_map_can_be_the_start() {
    let m = model("LEVEL");
    let r = start(&m, 7);
    let s = &r.w.s;
    let id = s.map_id("LEVEL").unwrap();
    let hero = s.player.unwrap();
    assert_eq!(s.at(hero).map(|p| p.map), Some(id));
}

#[test]
fn the_same_seed_makes_the_same_map() {
    let m = model("HOME");
    let mut maps = Vec::new();
    for seed in [7, 7, 8, 9, 10] {
        let mut r = start(&m, seed);
        go(&mut r, "LEVEL").unwrap();
        maps.push(picture(&r, "LEVEL"));
    }
    assert_eq!(maps[0], maps[1]);
    assert!(maps[2..].iter().any(|p| *p != maps[0]), "{maps:#?}");
}

#[test]
fn a_keyed_seed_does_not_depend_on_the_game_stream() {
    let m = model("HOME");
    let mut a = start(&m, 7);
    go(&mut a, "KEYED").unwrap();
    let mut b = start(&m, 7);
    for _ in 0..5 {
        act(&mut b, "BURN", vec![]).unwrap();
    }
    go(&mut b, "KEYED").unwrap();
    assert_eq!(picture(&a, "KEYED"), picture(&b, "KEYED"));
    assert_eq!(a.w.rng, {
        let mut c = start(&m, 7);
        go(&mut c, "KEYED").unwrap();
        c.w.rng
    });
    // another depth is another level
    let mut c = start(&m, 7);
    act(&mut c, "DEEPER", vec![]).unwrap();
    go(&mut c, "KEYED").unwrap();
    let mut d = start(&m, 7);
    act(&mut d, "DEEPER", vec![]).unwrap();
    go(&mut d, "KEYED").unwrap();
    assert_eq!(picture(&c, "KEYED"), picture(&d, "KEYED"));
    assert_ne!(picture(&a, "KEYED"), picture(&c, "KEYED"));
}

#[test]
fn a_generator_does_not_write_game_or_travel() {
    let m = model("HOME");
    let mut r = start(&m, 7);
    let e = go(&mut r, "BAD_GAME").unwrap_err();
    assert!(e.contains("reads `game` but does not write it"), "{e}");
    let mut r = start(&m, 7);
    let e = go(&mut r, "BAD_TRAVEL").unwrap_err();
    assert!(e.contains("`travel` is not allowed in a generator"), "{e}");
}

#[test]
fn a_missing_arrival_names_the_generator() {
    let m = model("HOME");
    let mut r = start(&m, 7);
    let e = go(&mut r, "NO_START").unwrap_err();
    assert!(e.contains("its generator `NO_LABEL` sets none"), "{e}");
}

#[test]
fn a_save_keeps_the_generated_map() {
    let m = model("HOME");
    let mut r = start(&m, 7);
    go(&mut r, "LEVEL").unwrap();
    let before = picture(&r, "LEVEL");
    let save = rlml_core::rt::save::Save::read(&r.save().write()).unwrap();
    let loaded = Runner::load(&m, &save).unwrap();
    assert_eq!(picture(&loaded, "LEVEL"), before);
    let s = &loaded.w.s;
    assert_eq!(
        s.maps[s.map_id("LEVEL").unwrap()].label("START"),
        r.w.s.maps[r.w.s.map_id("LEVEL").unwrap()].label("START")
    );
}

#[test]
fn a_transient_map_is_made_again_on_the_next_arrival() {
    let m = model("HOME");
    let mut r = start(&m, 7);
    go(&mut r, "LEVEL").unwrap();
    let first = picture(&r, "LEVEL");
    let id = r.w.s.map_id("LEVEL").unwrap();
    go(&mut r, "HOME").unwrap();
    assert!(r.w.s.maps[id].discarded);
    go(&mut r, "LEVEL").unwrap();
    assert_eq!(r.w.s.map_id("LEVEL"), Some(id), "the same place");
    assert!(!r.w.s.maps[id].discarded);
    assert_ne!(picture(&r, "LEVEL"), first, "a new seed");
}
