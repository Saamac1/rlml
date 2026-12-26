//! The generation examples played through (RLML-generointi.md step 7):
//! `esimerkit/luolasto` goes down its stairs to a new level, up again and
//! out to the surface and back, and `esimerkit/biomit` walks on the
//! standard library's world. The player walks by the engine's routes.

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

fn model(example: &str) -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = repo.join("esimerkit").join(example);
    read_tree(&game, &game, &mut f.game);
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

fn here(r: &Runner) -> Pos {
    r.w.s.at(r.w.s.player.unwrap()).unwrap()
}

/// Walks the player to `goal` a step at a time, routing again after each
/// step; stops at the goal, when the player travels (another map, or a
/// jump on a map made again) or after `max`.
fn walk(r: &mut Runner, goal: Pos, max: usize) {
    let mut prev = here(r);
    for _ in 0..max {
        let at = here(r);
        if at == goal || at.map != prev.map || at.distance(prev) > 1 {
            return;
        }
        prev = at;
        let me = r.w.s.player.unwrap();
        let route = r.w.route(at, &[goal], Some(me));
        let next = *route
            .first()
            .unwrap_or_else(|| panic!("no route from {at:?} to {goal:?}"));
        let dir = Dir::ALL
            .into_iter()
            .find(|d| d.delta() == (next.x - at.x, next.y - at.y))
            .unwrap();
        let n = r.awaiting().unwrap();
        r.input(
            n,
            &CommandValue {
                name: "STD.MOVE".into(),
                args: vec![(None, Value::Dir(dir))],
            },
        )
        .unwrap();
        assert_eq!(r.run(0).unwrap(), Status::Input, "the player lives");
    }
    panic!("not there in {max} steps");
}

fn label(r: &Runner, map: &str, l: &str) -> Pos {
    let s = &r.w.s;
    let id = s.map_id(map).unwrap();
    let (x, y) = s.maps[id].label(l)[0];
    Pos { map: id, x, y }
}

fn depth(r: &Runner) -> i64 {
    r.w.s
        .game
        .components
        .iter()
        .find(|c| c.name == "DEPTH")
        .and_then(|c| c.get("now"))
        .and_then(|v| v.as_number())
        .unwrap()
}

fn tiles(r: &Runner, map: &str) -> Vec<Option<String>> {
    let s = &r.w.s;
    s.maps[s.map_id(map).unwrap()].tiles[0].clone()
}

#[test]
fn the_dungeons_stairs_lead_to_a_new_deeper_level() {
    let m = model("luolasto");
    let mut r = start(&m, 7);
    assert_eq!(depth(&r), 1);
    assert_eq!(here(&r), label(&r, "DUNGEON", "ARRIVE"));
    let first = tiles(&r, "DUNGEON");
    let down = label(&r, "DUNGEON", "DOWN");
    walk(&mut r, down, 200);
    assert_eq!(depth(&r), 2, "the stairs went one level down");
    assert_ne!(tiles(&r, "DUNGEON"), first, "a new level in the same map");
    assert_eq!(
        here(&r),
        label(&r, "DUNGEON", "ARRIVE"),
        "beside the stairs up"
    );
    // up again: the first level as it was, beside its stairs down
    let second = tiles(&r, "DUNGEON");
    let up = label(&r, "DUNGEON", "START");
    walk(&mut r, up, 200);
    assert_eq!(depth(&r), 1);
    assert_eq!(
        tiles(&r, "DUNGEON"),
        first,
        "the keyed seed: the same level"
    );
    assert_eq!(here(&r), label(&r, "DUNGEON", "RETURN"));
    // the keyed seed: depth 2 is the same level in another game too
    let mut other = start(&m, 7);
    let down = label(&other, "DUNGEON", "DOWN");
    walk(&mut other, down, 200);
    assert_eq!(tiles(&other, "DUNGEON"), second);
}

#[test]
fn the_first_levels_stairs_lead_up_to_the_surface_and_back() {
    let m = model("luolasto");
    let mut r = start(&m, 7);
    let up = label(&r, "DUNGEON", "START");
    walk(&mut r, up, 200);
    let s = &r.w.s;
    assert_eq!(s.maps[here(&r).map].name, "SURFACE");
    assert_eq!(here(&r), label(&r, "SURFACE", "CAVE_EXIT"));
    assert_eq!(depth(&r), 1);
    let cave = label(&r, "SURFACE", "CAVE");
    walk(&mut r, cave, 10);
    assert_eq!(r.w.s.maps[here(&r).map].name, "DUNGEON");
    assert_eq!(here(&r), label(&r, "DUNGEON", "ARRIVE"));
    assert_eq!(depth(&r), 1);
}

#[test]
fn a_vault_with_gold_from_depth_three() {
    let m = model("luolasto");
    for d in 1..=5 {
        let mut r = start(&m, 7);
        r.inspect_set("game.DEPTH.now", &d.to_string()).unwrap();
        let id = r.w.s.map_id("DUNGEON").unwrap();
        r.w.s.maps[id].discarded = true;
        let before = r.w.s.entities.len();
        r.w.load_map("DUNGEON").unwrap();
        let s = &r.w.s;
        let made = |kind: &str| {
            (before..s.entities.len())
                .filter(|&e| s.get(e).alive && s.get(e).kind == kind)
                .count()
        };
        let (gold, rats) = (made("GOLD"), made("RAT") as i64);
        assert_eq!(gold, usize::from(d >= 3), "depth {d}");
        assert!((d..=d + 2).contains(&rats), "depth {d}: {rats} rats");
    }
}

#[test]
fn the_world_is_walked_on() {
    let m = model("biomit");
    let mut r = start(&m, 7);
    let s = &r.w.s;
    let at = here(&r);
    assert_eq!(s.maps[at.map].name, "EARTH");
    assert_eq!((s.maps[at.map].width, s.maps[at.map].height), (256, 120));
    assert_eq!(at, label(&r, "EARTH", "START"));
    // a cell eight steps away that the hero can reach, and there
    let me = s.player.unwrap();
    let goal = (0..120)
        .flat_map(|y| (0..256).map(move |x| Pos { map: at.map, x, y }))
        .filter(|p| p.distance(at) == 8)
        .find(|p| r.w.route(at, &[*p], Some(me)).len() == 8)
        .expect("a cell eight steps away");
    walk(&mut r, goal, 20);
    assert_eq!(here(&r), goal);
}
