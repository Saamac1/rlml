//! The standard library's room edges (STD 5, `EDGE_STEP`): a step outward
//! into an edge opening comes out at the same place of the neighbour's
//! opposite edge, an opening without a neighbour is a dead end, and a
//! jump that is not a step does not cross. A game's `EDGE_TO` changes the
//! neighbours.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::play::Session;
use rlml_core::rt::state::Place;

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

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- default blocks none lit

map ROOM_A

```
#####
W@..E
##N##
```

legend:
- # WALL
- . FLOOR
- @ FLOOR as START
- W FLOOR as W
- E FLOOR as E
- N FLOOR as S

vars:
- E ROOM_B

map ROOM_B

```
#####
W...E
#####
```

legend:
- # WALL
- . FLOOR
- W FLOOR as W
- E FLOOR as E

vars:
- W ROOM_A
- E ROOM_A

keys GAME
- MOVE.EAST l
- MOVE.WEST h
- MOVE.SOUTH j
- JUMP x

```roguescript
command JUMP() cost 120:
    move(actor, to: pos(4, 1))
```
"#;

fn model() -> Model {
    model_with("")
}

fn model_with(extra: &str) -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), format!("{GAME}\n{extra}"));
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    m
}

fn at(s: &Session) -> (String, i32, i32) {
    let w = &s.r.w;
    match w.s.get(w.s.player.unwrap()).place {
        Place::Map(p) => (w.s.maps[p.map].name.clone(), p.x, p.y),
        _ => panic!("the player is off the map"),
    }
}

fn press(s: &mut Session, keys: &str) -> (String, i32, i32) {
    for k in keys.split_whitespace() {
        s.press(k).unwrap();
    }
    at(s)
}

fn cell(map: &str, x: i32, y: i32) -> (String, i32, i32) {
    (map.to_string(), x, y)
}

#[test]
fn a_step_out_of_an_edge_comes_in_at_the_neighbours_opposite_edge() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    assert_eq!(at(&s), cell("ROOM_A", 1, 1));
    // ROOM_A has a west opening but no `W` variable: a dead end
    assert_eq!(press(&mut s, "h"), cell("ROOM_A", 0, 1));
    // east into ROOM_B's west edge, and on through its east edge, which
    // wraps back into ROOM_A's west edge
    assert_eq!(press(&mut s, "l l l l"), cell("ROOM_B", 0, 1));
    assert_eq!(press(&mut s, "l l l l"), cell("ROOM_A", 0, 1));
    // the arrival cell is in the edge group itself, and a step along or
    // back from it does not bounce
    assert_eq!(press(&mut s, "l h"), cell("ROOM_A", 0, 1));
    // and west: a step back out of the arrival cell, past the map's
    // edge, goes back through the same opening (`EDGE_LEAVE`)
    assert_eq!(press(&mut s, "l l l l"), cell("ROOM_B", 0, 1));
    assert_eq!(press(&mut s, "h"), cell("ROOM_A", 4, 1));
    // out of ROOM_B's west edge by a step into it, too
    assert_eq!(press(&mut s, "l l h"), cell("ROOM_A", 4, 1));
}

#[test]
fn a_jump_onto_an_edge_is_not_a_step_and_does_not_cross() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    assert_eq!(press(&mut s, "x"), cell("ROOM_A", 4, 1));
}

#[test]
fn an_opening_with_its_label_but_no_variable_stays_put() {
    let m = model();
    let mut s = Session::start(&m, 7).unwrap();
    // the south opening is labelled `S`, and ROOM_A has no `S` variable
    assert_eq!(press(&mut s, "l j"), cell("ROOM_A", 2, 2));
}

#[test]
fn a_games_edge_to_changes_the_neighbour() {
    // the west opening leads to ROOM_B though ROOM_A has no `W` variable,
    // and the east one nowhere
    let m = model_with(
        "```roguescript\n\
         override query STD.EDGE_TO(who: entity, side: label) -> name:\n    \
         if side == W:\n        return ROOM_B\n    return none\n```\n",
    );
    let mut s = Session::start(&m, 7).unwrap();
    assert_eq!(press(&mut s, "l l l"), cell("ROOM_A", 4, 1));
    assert_eq!(press(&mut s, "h h h h"), cell("ROOM_B", 4, 1));
}
