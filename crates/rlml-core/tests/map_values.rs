//! Findings of the Adventure test, step 2 (RLML-adventure.md): the
//! direction between two cells (`dir_to`, M 9.3), a label as a value where
//! the type is `label` (RS 2.6), `travel` to a cell of another map
//! (`travel(e, to: p)`, RS 6.4), and several labels on one cell with
//! `align` by a named group (D 8.5).

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::play::Session;
use rlml_core::rt::state::Place;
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

const GAME: &str = r#"game T
- start ROOM_A
- keys GAME
- OUT

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- default blocks none lit

entity MARK
- MARKED
- BAG

entity ROCK
- blocks move

map ROOM_A

```
##D##
W@.mE
##D##
```

legend:
- # WALL
- . FLOOR
- @ FLOOR as START
- W FLOOR as W
- E FLOOR as E as DOOR
- D FLOOR as DOOR
- m FLOOR with MARK

map ROOM_B

```
#####
W...E
W...E
#####
```

legend:
- # WALL
- . FLOOR
- W FLOOR as W
- E FLOOR as E

map ROOM_C

```
#####
R...#
W...#
W...#
#####
```

legend:
- # WALL
- . FLOOR
- W FLOOR as W
- R FLOOR as W with ROCK

menu MENU_T
- HOP
- BACK back

keys GAME
- MOVE.EAST l
- STD.WAIT .
- TO_C c
- HIDE x
- HOP p
- open MENU_T m
- DIRS d
- EDGE e
- TO_B b
- ALIGNED a
- FETCH f
- BRING w
- ROCK_OFF o
- ROCK_ON i

component MARKED

component BAG
- items collection

component OUT
- a dir default none
- b dir default none
- c dir default none
- d dir default none
- edge name default none
- east bool default false
- mark entity default none
- hops number default 0
- seen_at bool default true
- bring bool default false
- free bool default false

```roguescript
on begin():
    game.OUT.mark = (entities() where it has MARKED).first

query EDGE_OF(p: pos) -> label:
    if p in label(W):
        return W
    if p in label(E):
        return E
    return none

fn GO(who: entity, l: label):
    travel(who, ROOM_B, at: l)

command DIRS() cost 0:
    game.OUT.a = dir_to(pos(1, 1), pos(2, 1))
    game.OUT.b = dir_to(pos(1, 1), pos(4, 0))
    game.OUT.c = dir_to(pos(1, 1), pos(1, 1))
    game.OUT.d = dir_to(pos(3, 1), pos(1, 2))

command EDGE() cost 0:
    game.OUT.edge = EDGE_OF(actor.at)
    game.OUT.east = EDGE_OF(actor.at) == E

command TO_B() cost 100:
    GO(actor, W)

command ALIGNED() cost 100:
    travel(actor, ROOM_B, at: W, align: E)

command FETCH() cost 0:
    travel(game.OUT.mark, to: actor.at + east)

command TO_C() cost 100:
    travel(actor, ROOM_C, at: W, align: E)

command HIDE() cost 100:
    bag = game.OUT.mark
    move(actor, to: bag.BAG.items)

command HOP() cost 0 anytime:
    game.OUT.hops += 1
    game.OUT.seen_at = actor.at != none

command BRING() cost 100:
    game.OUT.bring = true
    travel(actor, ROOM_C, at: W, align: E)

after arrive(who, m, p) as BROUGHT when who == player and game.OUT.bring:
    game.OUT.bring = false
    travel(game.OUT.mark, to: p + east)

command ROCK_OFF() cost 0:
    rock = (entities() where it.kind == ROCK).first
    remove(rock, blocks)
    game.OUT.free = not blocks(rock.at, move, tiles: false)

command ROCK_ON() cost 0:
    rock = (entities() where it.kind == ROCK).first
    add(rock, blocks(move))
    game.OUT.free = not blocks(rock.at, move, tiles: false)
```
"#;

fn model() -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), GAME.into());
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    m
}

fn place(s: &Session, e: usize) -> (String, i32, i32) {
    let w = &s.r.w;
    match w.s.get(e).place {
        Place::Map(p) => (w.s.maps[p.map].name.clone(), p.x, p.y),
        _ => panic!("off the map"),
    }
}

fn at(s: &Session) -> (String, i32, i32) {
    place(s, s.r.w.s.player.unwrap())
}

fn out(s: &Session, field: &str) -> Value {
    let c = s.r.w.s.game.components.iter().find(|c| c.name == "OUT");
    c.and_then(|c| c.get(field)).cloned().unwrap()
}

fn press(s: &mut Session, keys: &str) {
    for k in keys.split_whitespace() {
        s.press(k).unwrap();
    }
}

fn cell(map: &str, x: i32, y: i32) -> (String, i32, i32) {
    (map.to_string(), x, y)
}

#[test]
fn dir_to_gives_the_step_toward_a_cell() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    press(&mut s, "d");
    assert_eq!(out(&s, "a").to_string(), "east");
    // farther away, the signs of the offset
    assert_eq!(out(&s, "b").to_string(), "northeast");
    assert_eq!(out(&s, "c").to_string(), "none");
    assert_eq!(out(&s, "d").to_string(), "southwest");
}

#[test]
fn a_label_is_a_value_where_the_type_is_label() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    press(&mut s, "e");
    assert_eq!(out(&s, "edge"), Value::None);
    // the east edge: a query returns the label, and it compares with one
    press(&mut s, "l l l e");
    assert_eq!(at(&s), cell("ROOM_A", 4, 1));
    assert_eq!(out(&s, "edge"), Value::Name("E".into()));
    assert_eq!(out(&s, "east"), Value::Bool(true));
    // a function's `label` parameter takes a label as written
    press(&mut s, "b");
    assert_eq!(at(&s).0, "ROOM_B");
    assert_eq!(at(&s).1, 0);
}

#[test]
fn a_bare_name_is_still_an_error_where_no_label_is_wanted() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = GAME.replace(
        "game.OUT.a = dir_to(",
        "game.OUT.a = NOWHERE\n    game.OUT.a = dir_to(",
    );
    f.game.insert("game.rlml".into(), game);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`NOWHERE` is not defined")),
        "{errors:#?}"
    );
}

#[test]
fn travel_to_a_cell_of_another_map() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    let mark = match out(&s, "mark") {
        Value::Entity(e) => e,
        v => panic!("{v:?}"),
    };
    assert_eq!(place(&s, mark), cell("ROOM_A", 3, 1));
    press(&mut s, "b");
    let me = at(&s);
    assert_eq!(me.0, "ROOM_B");
    // the mark comes from ROOM_A to the cell east of the player
    press(&mut s, "f");
    assert_eq!(place(&s, mark), cell("ROOM_B", me.1 + 1, me.2));
}

#[test]
fn a_cell_has_several_labels_and_align_names_the_group() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    let a = &s.r.w.s.maps[0];
    assert_eq!(a.label("E"), &[(4, 1)]);
    assert_eq!(a.label("DOOR"), &[(2, 0), (4, 1), (2, 2)]);
    // the east cell is 0 in `E` but 1 in `DOOR`, which comes first in the
    // map's groups; `align: E` takes the index in `E`
    press(&mut s, "l l l a");
    assert_eq!(at(&s), cell("ROOM_B", 0, 1));
}

#[test]
fn a_blocking_traveller_lands_on_the_groups_nearest_free_cell() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    // `align: E` gives the first cell of ROOM_C's `W`, where a rock is
    press(&mut s, "l l l c");
    assert_eq!(at(&s), cell("ROOM_C", 0, 2));
}

#[test]
fn an_anytime_command_runs_without_the_turn_and_replays() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    // into the mark's bag: the player has no turn there
    press(&mut s, "x");
    assert!(matches!(
        s.r.w.s.get(s.r.w.s.player.unwrap()).place,
        Place::In { .. }
    ));
    assert_eq!(s.press(".").unwrap(), "(no turn: a round goes by)");
    let time = s.r.w.s.game.time;
    assert_eq!(s.press("p").unwrap(), "HOP");
    assert_eq!(s.r.w.s.game.time, time, "no time");
    assert_eq!(out(&s, "hops"), Value::Number(1));
    // a collection's member has no cell (RS 2.6)
    assert_eq!(out(&s, "seen_at"), Value::Bool(false));
    // the input log plays the same game again
    let keys = ["x", ".", "p", ".", "p"];
    let (_, log) = rlml_core::rt::play::transcript_and_log(&m, 7, &keys).unwrap();
    let r = rlml_core::rt::input::Replay::start(&m, &log)
        .unwrap()
        .finish()
        .unwrap();
    let c = r.w.s.game.components.iter().find(|c| c.name == "OUT");
    assert_eq!(c.and_then(|c| c.get("hops")), Some(&Value::Number(2)));
}

#[test]
fn a_session_without_a_screen_chooses_from_a_menu() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    assert_eq!(
        s.press("m").unwrap(),
        "open MENU_T | menu MENU_T: 1 HOP, 2 BACK"
    );
    assert_eq!(s.press("1").unwrap(), "menu.choose HOP: HOP");
    assert_eq!(out(&s, "hops"), Value::Number(1));
    press(&mut s, "m");
    assert_eq!(s.press("2").unwrap(), "menu.back");
    assert_eq!(s.press("9").unwrap(), "(key `9` is not bound)");
}

#[test]
fn an_anytime_command_is_free_and_asks_nothing() {
    for (bad, want) in [
        (
            "command HOP() cost 0 anytime:",
            "command HOP() cost 120 anytime:",
        ),
        (
            "command HOP() cost 0 anytime:",
            "command HOP(n: number) cost 0 anytime:",
        ),
    ] {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut f = MemFiles::default();
        read_tree(&repo, &repo.join("lib"), &mut f.engine);
        f.game.insert("game.rlml".into(), GAME.replace(bad, want));
        let (_, r) = rlml_core::check_game(&f, "game.rlml");
        let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
        assert!(
            errors.iter().any(|e| e.contains("an `anytime` command")),
            "{want}: {errors:#?}"
        );
    }
}

/// A travel called by an `arrive` handler is done at the same action's
/// end: the mark is beside the player before anyone acts again (M 6.7).
#[test]
fn a_travel_from_an_arrive_handler_is_done_in_the_same_action() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    press(&mut s, "w");
    assert_eq!(at(&s).0, "ROOM_C");
    let (_, x, y) = at(&s);
    let mark =
        s.r.w
            .s
            .entities
            .iter()
            .position(|e| e.kind == "MARK")
            .unwrap();
    assert_eq!(place(&s, mark), cell("ROOM_C", x + 1, y));
}

/// `remove(e, blocks)` and `add(e, blocks(move))` name the engine
/// component, though the query `blocks(p, what)` has its name (M 9.5).
#[test]
fn blocks_is_removed_and_added_as_a_component() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    press(&mut s, "c o");
    assert_eq!(out(&s, "free"), Value::Bool(true));
    press(&mut s, "i");
    assert_eq!(out(&s, "free"), Value::Bool(false));
    // a value that is not written as in data is an error
    let mut f = MemFiles::default();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert(
        "game.rlml".into(),
        GAME.replace("add(rock, blocks(move))", "add(rock, blocks(1))"),
    );
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`blocks(…)` takes what it blocks")),
        "{errors:#?}"
    );
}
