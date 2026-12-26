//! Several active maps (M 6.1.8, M 6.1.10, RLML-aktiiviset-kartat.md
//! step 1): the members' maps and their neighbourhoods run in one queue by
//! the game's time, `turn` reaches every active map, a map freezes when no
//! neighbourhood holds it and thaws with its clock going on, and saves and
//! replays keep it all.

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

/// Two seats: seat 1 in the HALL, seat 2 in the YARD. Every map has a rat
/// that counts its own turns (`STEPS`) and the rounds that reach it
/// (`TICKS`). FIELDS takes more `game` rows.
const GAME: &str = r#"game T
- start HALL
- seats 1..2
FIELDS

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
- ai behavior COUNTER
- STEPS
- TICKS

map HALL

```
#######
#AB..R#
#######
```

legend:
- # WALL
- A FLOOR as START
- B FLOOR as P2
- R FLOOR as DEN
- . FLOOR

map YARD

```
#######
#A...R#
#######
```

legend:
- # WALL
- A FLOOR as GATE
- R FLOOR as YARD_DEN
- . FLOOR

map SHED

```
#####
#A.R#
#####
```

legend:
- # WALL
- A FLOOR as SHED_DOOR
- R FLOOR as SHED_DEN
- . FLOOR

map CELLAR transient

```
#####
#A.R#
#####
```

legend:
- # WALL
- A FLOOR as C_IN
- R FLOOR with RAT
- . FLOOR

map ROOF

```
#####
#A.R#
#####
```

legend:
- # WALL
- A FLOOR as HATCH
- R FLOOR as ROOF_DEN
- . FLOOR

```roguescript
component STEPS(n: number = 0)

component TICKS(n: number = 0):
    on turn():
        self.TICKS.n += 1

override on begin() as STD.SPAWN_PLAYER:
    control(spawn(HERO, at: label(START)), seat: 1)
    control(spawn(HERO, map: YARD, at: GATE), seat: 2)
    spawn(RAT, at: label(DEN))
    spawn(RAT, map: YARD, at: YARD_DEN)
    spawn(RAT, map: SHED, at: SHED_DEN)
    spawn(RAT, map: ROOF, at: ROOF_DEN)

command TICK() cost 120:
    actor.STEPS.n += 1
    return true

ai COUNTER:
    return TICK()

command TO_HALL() cost 120:
    travel(actor, HALL, at: P2)
    return true

command TO_YARD() cost 120:
    travel(actor, YARD, at: GATE)
    return true

command TO_CELLAR() cost 120:
    travel(actor, CELLAR, at: C_IN)
    return true

query NEAR(m: name) -> list name:
    if m == HALL:
        return [SHED]
    if m == SHED:
        return [ROOF]
    return [m]
```
"#;

fn model(fields: &str) -> Model {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("FIELDS", fields));
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        !r.has_errors(),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
    m
}

fn start(m: &Model) -> Runner<'_> {
    let mut w = World::new_game_seats(m, 7, Some(2)).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    r
}

fn cmd(name: &str) -> CommandValue {
    CommandValue {
        name: name.into(),
        args: vec![],
    }
}

/// The awaited seat does `name`.
fn act(r: &mut Runner, name: &str) -> u8 {
    assert_eq!(r.run(0).unwrap(), Status::Input);
    let n = r.awaiting().unwrap();
    r.input(n, &cmd(name)).unwrap();
    n
}

/// Every seat waits, `turns` times; the seats in the order they acted.
fn wait(r: &mut Runner, turns: usize) -> Vec<u8> {
    (0..turns).map(|_| act(r, "STD.WAIT")).collect()
}

/// The rat on `map`: its turns and the rounds that reached it.
fn rat(r: &Runner, map: &str) -> (i64, i64) {
    let s = &r.w.s;
    let id = s.map_id(map).unwrap();
    let e = s
        .entities_on(id)
        .into_iter()
        .find(|&e| s.get(e).kind == "RAT")
        .unwrap();
    let n = |c: &str| {
        s.get(e)
            .get(c)
            .and_then(|c| c.get("n"))
            .and_then(|v| v.as_number())
            .unwrap()
    };
    (n("STEPS"), n("TICKS"))
}

fn frozen(r: &Runner, map: &str) -> bool {
    let s = &r.w.s;
    s.maps[s.map_id(map).unwrap()].frozen_at.is_some()
}

#[test]
fn members_on_two_maps_share_the_time() {
    let m = model("");
    let mut r = start(&m);
    let order = wait(&mut r, 8);
    assert_eq!(order, [1, 2, 1, 2, 1, 2, 1, 2], "the seats take turns");
    let (hall, yard) = (rat(&r, "HALL"), rat(&r, "YARD"));
    assert!(
        hall.0 >= 3 && yard.0 >= 3,
        "both rats act: {hall:?} {yard:?}"
    );
    assert!(
        hall.1 >= 3 && hall.1 == yard.1,
        "both get the rounds: {hall:?} {yard:?}"
    );
    // a map without members stands, frozen
    assert_eq!(rat(&r, "SHED"), (0, 0));
    assert!(frozen(&r, "SHED") && !frozen(&r, "HALL") && !frozen(&r, "YARD"));
}

#[test]
fn a_map_freezes_when_its_last_member_leaves_and_its_clock_goes_on() {
    let m = model("");
    let mut r = start(&m);
    wait(&mut r, 4);
    // seat 2 goes to the HALL: the YARD is left without members
    assert_eq!(act(&mut r, "STD.WAIT"), 1);
    assert_eq!(act(&mut r, "TO_HALL"), 2);
    wait(&mut r, 2);
    assert!(frozen(&r, "YARD"));
    let before = rat(&r, "YARD");
    let clock = |r: &Runner| {
        let s = &r.w.s;
        s.maps[s.map_id("YARD").unwrap()].clock(s.game.time)
    };
    let stood = clock(&r);
    wait(&mut r, 10);
    assert_eq!(rat(&r, "YARD"), before, "a frozen map's rat stands");
    assert_eq!(clock(&r), stood, "and so does its clock");
    // back to the YARD: it thaws and goes on from where it stood
    let n = loop {
        if act(&mut r, "STD.WAIT") == 1 {
            break 2;
        }
    };
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(n));
    r.input(n, &cmd("TO_YARD")).unwrap();
    wait(&mut r, 4);
    assert!(!frozen(&r, "YARD"));
    let after = rat(&r, "YARD");
    assert!(
        after.0 > before.0 && after.0 <= before.0 + 3,
        "the rat goes on without catching up: {before:?} → {after:?}"
    );
}

#[test]
fn neighbors_keep_maps_active_one_step_wide() {
    let m = model("- neighbors NEAR");
    let mut r = start(&m);
    wait(&mut r, 8);
    let shed = rat(&r, "SHED");
    assert!(
        shed.0 >= 3 && shed.1 >= 3,
        "the HALL's neighbour runs: {shed:?}"
    );
    assert!(!frozen(&r, "SHED"));
    // the SHED's own neighbour does not come along
    assert_eq!(rat(&r, "ROOF"), (0, 0));
    assert!(frozen(&r, "ROOF"));
    // the YARD has no neighbours; its rat runs as a member's map
    assert!(rat(&r, "YARD").0 >= 3);
}

#[test]
fn a_neighbors_query_of_the_wrong_shape_is_a_load_error() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = GAME.replace("FIELDS", "- neighbors BAD").replace(
        "query NEAR(",
        "query BAD(m: name) -> bool:\n    return true\n\nquery NEAR(",
    );
    f.game.insert("game.rlml".into(), game);
    let (_, report) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        report.errors().any(|d| d
            .to_string()
            .contains("must be `query BAD(m: name) -> list name`")),
        "{:#?}",
        report.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

#[test]
fn saves_and_replays_keep_two_active_maps() {
    use rlml_core::rt::input::{InputLog, Replay};
    use rlml_core::rt::save::Save;
    let m = model("- neighbors NEAR");
    let mut r = start(&m);
    wait(&mut r, 5);
    let save = Save::read(&r.save().write()).unwrap();
    let mut loaded = Runner::load(&m, &save).unwrap();
    wait(&mut r, 6);
    wait(&mut loaded, 6);
    assert!(loaded.w.s == r.w.s, "the loaded game goes on the same");
    r.run(0).unwrap();
    let text = r.input_log().write().unwrap();
    let again = Replay::run(&m, &InputLog::read(&text).unwrap()).unwrap();
    assert!(again.w.s == r.w.s, "the replay comes to the same");
}

/// The rat in the CELLAR now, if the map is there.
fn cellar_rat(r: &Runner) -> Option<usize> {
    let s = &r.w.s;
    let id = s.map_id("CELLAR")?;
    s.entities_on(id)
        .into_iter()
        .find(|&e| s.get(e).kind == "RAT")
}

/// Seat `n` does `name` on its next turn; the others wait.
fn as_seat(r: &mut Runner, n: u8, name: &str) {
    loop {
        assert_eq!(r.run(0).unwrap(), Status::Input);
        let now = r.awaiting().unwrap();
        if now == n {
            r.input(n, &cmd(name)).unwrap();
            return;
        }
        r.input(now, &cmd("STD.WAIT")).unwrap();
    }
}

#[test]
fn a_transient_map_is_discarded_when_left_and_made_again() {
    let m = model("");
    let mut r = start(&m);
    as_seat(&mut r, 2, "TO_CELLAR");
    wait(&mut r, 6);
    let first = cellar_rat(&r).unwrap();
    assert!(
        rat_steps(&r, first) > 0,
        "the rat acts while seat 2 is there"
    );
    // seat 2 leaves: the map and its rat are gone
    as_seat(&mut r, 2, "TO_YARD");
    wait(&mut r, 2);
    let id = r.w.s.map_id("CELLAR").unwrap();
    assert!(r.w.s.maps[id].discarded);
    assert!(!r.w.s.get(first).alive, "its handles die");
    // a save keeps it discarded
    let save = rlml_core::rt::save::Save::read(&r.save().write()).unwrap();
    let loaded = Runner::load(&m, &save).unwrap();
    assert!(loaded.w.s.maps[id].discarded);
    // back again: a new map in the same place, a new rat
    as_seat(&mut r, 2, "TO_CELLAR");
    wait(&mut r, 2);
    assert_eq!(r.w.s.map_id("CELLAR"), Some(id));
    assert!(!r.w.s.maps[id].discarded);
    let second = cellar_rat(&r).unwrap();
    assert_ne!(second, first);
}

#[test]
fn travel_to_its_own_transient_map_makes_it_again_when_alone() {
    let m = model("");
    let mut r = start(&m);
    as_seat(&mut r, 2, "TO_CELLAR");
    wait(&mut r, 2);
    let first = cellar_rat(&r).unwrap();
    // alone: the map is made again before the arrival
    as_seat(&mut r, 2, "TO_CELLAR");
    wait(&mut r, 1);
    let second = cellar_rat(&r).unwrap();
    assert!(!r.w.s.get(first).alive && second != first);
    let hero2 = r.w.s.active(2).unwrap();
    assert!(r.w.s.get(hero2).alive, "the traveller stays");
    // with seat 1 there too, it is a move within the map
    as_seat(&mut r, 1, "TO_CELLAR");
    wait(&mut r, 2);
    as_seat(&mut r, 2, "TO_CELLAR");
    wait(&mut r, 1);
    assert_eq!(cellar_rat(&r), Some(second), "the map stays");
}

fn rat_steps(r: &Runner, e: usize) -> i64 {
    r.w.s
        .get(e)
        .get("STEPS")
        .and_then(|c| c.get("n"))
        .and_then(|v| v.as_number())
        .unwrap()
}

#[test]
fn every_members_map_remembers_what_its_members_see() {
    // seat 2 sees one cell around it in the YARD
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = GAME.replace("FIELDS", "").replace(
        "entity HERO\n- blocks move\n",
        "entity HERO\n- blocks move\n- sight radius 1\n",
    );
    f.game.insert("game.rlml".into(), game);
    let (m, report) = rlml_core::check_game(&f, "game.rlml");
    assert!(!report.has_errors());
    let mut r = start(&m);
    let yard = r.w.s.map_id("YARD").unwrap();
    assert!(!r.w.s.maps[yard].remembered.contains(&(3, 1)));
    // seat 2 steps east; at seat 1's turn the map area shows the HALL,
    // and the YARD remembers what seat 2 sees from its new cell
    as_seat(&mut r, 2, "STD.MOVE.EAST");
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(1));
    assert_eq!(r.w.s.map_id("HALL"), r.w.s.area_map());
    assert!(
        r.w.s.maps[yard].remembered.contains(&(3, 1)),
        "{:?}",
        r.w.s.maps[yard].remembered
    );
}

#[test]
fn the_inspector_shows_the_active_maps() {
    let m = model("- neighbors NEAR");
    let mut r = start(&m);
    wait(&mut r, 2);
    let roots = r.inspect("").unwrap().lines("");
    assert!(
        roots.contains(&"active maps: HALL, SHED, YARD".to_string()),
        "{roots:#?}"
    );
    let maps = r.inspect("maps").unwrap().lines("maps");
    assert!(
        maps.iter()
            .any(|l| l.contains("ROOF") && l.contains("frozen")),
        "{maps:#?}"
    );
    as_seat(&mut r, 2, "TO_CELLAR");
    as_seat(&mut r, 2, "TO_YARD");
    wait(&mut r, 2);
    let maps = r.inspect("maps").unwrap().lines("maps");
    assert!(
        maps.iter()
            .any(|l| l.contains("CELLAR") && l.contains("discarded")),
        "{maps:#?}"
    );
}
