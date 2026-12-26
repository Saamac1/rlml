//! Running the game: the new game of the STD minigame (M 5.1, M 3.2,
//! D 8) and instances from data.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::state::Place;
use rlml_core::rt::value::{Pos, Value};
use rlml_core::rt::world::World;

fn read_tree(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        // sound files are not text
        if p.extension().is_some_and(|x| x == "mid") {
            continue;
        }
        // hidden files, such as Finder's `.DS_Store`, are not game data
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

fn repo() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(game: &[(&str, &str)]) -> MemFiles {
    let mut f = MemFiles::default();
    read_tree(&repo(), &repo().join("lib"), &mut f.engine);
    for (p, s) in game {
        f.game.insert(p.to_string(), s.to_string());
    }
    f
}

fn mini() -> MemFiles {
    let mut f = files(&[]);
    let game = repo().join("esimerkit/mini");
    read_tree(&game, &game, &mut f.game);
    f
}

fn model(f: &MemFiles) -> Model {
    let (m, r) = rlml_core::check_game(f, "game.rlml");
    assert!(
        !r.has_errors(),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
    m
}

/// Cells of a character in a map file's first drawing after `map NAME`.
fn cells_of(src: &str, map: &str, c: char) -> Vec<(i32, i32)> {
    let start = src.find(&format!("map {map}")).unwrap();
    let body = &src[start..];
    let fence = body.find("```\n").unwrap() + 4;
    let end = body[fence..].find("```").unwrap() + fence;
    let mut out = Vec::new();
    for (y, row) in body[fence..end].lines().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch == c {
                out.push((x as i32, y as i32));
            }
        }
    }
    out
}

fn field<'a>(w: &'a World, e: usize, comp: &str, f: &str) -> &'a Value {
    w.s.get(e)
        .get(comp)
        .unwrap_or_else(|| panic!("no {comp}"))
        .get(f)
        .unwrap_or_else(|| panic!("no {comp}.{f}"))
}

#[test]
fn new_minigame() {
    let f = mini();
    let m = model(&f);
    let w = World::new_game(&m, 7).unwrap();
    let caves = &f.game["maps/caves.rlml"];
    assert_eq!(
        w.s.maps.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["CAVE_A"],
        "only the start map is loaded"
    );
    let a = &w.s.maps[0];
    let (sx, sy) = cells_of(caves, "CAVE_A", '@')[0];
    assert_eq!(
        w.s.game.at.cells(),
        [Pos {
            map: 0,
            x: sx,
            y: sy
        }],
        "`at SPAWN`"
    );
    assert_eq!(a.tile(0, 0, 0), Some("WALL"));
    assert_eq!(a.tile(0, sx, sy), Some("FLOOR"));
    let (dx, dy) = cells_of(caves, "CAVE_A", '>')[0];
    assert_eq!(a.tile(0, dx, dy), Some("STAIR.down"));
    assert_eq!(a.label("START"), [(dx, dy)]);

    let rats: Vec<usize> = (0..w.s.entities.len())
        .filter(|&e| w.s.get(e).kind == "RAT")
        .collect();
    let rat_cells: Vec<(i32, i32)> = rats
        .iter()
        .map(|&e| match w.s.get(e).place {
            Place::Map(p) => (p.x, p.y),
            _ => panic!("a rat off the map"),
        })
        .collect();
    assert_eq!(
        rat_cells,
        cells_of(caves, "CAVE_A", 'r'),
        "rats in reading order"
    );
    let r = rats[0];
    assert_eq!(field(&w, r, "STD.HP", "now"), &Value::Number(3));
    assert_eq!(
        field(&w, r, "STD.HP", "max"),
        &Value::Number(3),
        "`max default now`"
    );
    assert_eq!(
        field(&w, r, "STD.MELEE", "damage"),
        &Value::Dice {
            n: 1,
            sides: 2,
            bonus: 0
        },
        "a dice field stays dice"
    );
    assert_eq!(field(&w, r, "STD.ALIGNMENT", "value"), &Value::Number(-100));
    assert_eq!(field(&w, r, "sight", "radius"), &Value::Number(6));
    assert_eq!(
        field(&w, r, "sight", "dark"),
        &Value::Number(1),
        "engine default"
    );
    assert_eq!(field(&w, r, "hearing", "acuity"), &Value::Number(0));
    assert_eq!(
        field(&w, r, "ai", "behavior"),
        &Value::Name("STD.HUNTER".into())
    );
    assert_eq!(
        field(&w, r, "render", "tile"),
        &Value::Name("GLYPH.RAT".into())
    );
    assert_eq!(
        field(&w, r, "blocks", "values"),
        &Value::List(vec![Value::Name("move".into())])
    );

    let stairs = (0..w.s.entities.len())
        .find(|&e| w.s.get(e).kind == "STAIRS_DOWN")
        .unwrap();
    assert_eq!(
        w.s.get(stairs).place,
        Place::Map(Pos {
            map: 0,
            x: dx,
            y: dy
        })
    );
    assert_eq!(
        field(&w, stairs, "STD.EXIT", "to"),
        &Value::Name("CAVE_B".into())
    );
    assert_eq!(
        field(&w, stairs, "STD.EXIT", "at"),
        &Value::Name("START".into())
    );

    // actors wake after the default cost (M 5.1, M 6.1.2), in creation order
    let wakes: Vec<(usize, i64)> = rats
        .iter()
        .map(|&e| (e, w.s.wake_of(e).unwrap().at))
        .collect();
    assert!(wakes.iter().all(|(_, at)| *at == 120), "{wakes:?}");
    let seqs: Vec<u64> = rats.iter().map(|&e| w.s.wake_of(e).unwrap().seq).collect();
    assert!(seqs.windows(2).all(|p| p[0] < p[1]));
    assert!(w.s.wake_of(stairs).is_none(), "no `ai`, no wake");
    assert_eq!(
        w.created.len(),
        w.s.entities.len(),
        "every instance waits for `created`"
    );
    assert_eq!(w.s.player, None, "`begin` creates the player");
}

#[test]
fn new_game_is_reproducible() {
    let m = model(&mini());
    let a = World::new_game(&m, 7).unwrap();
    let b = World::new_game(&m, 7).unwrap();
    assert_eq!(a.s, b.s);
    assert_eq!(a.rng, b.rng);
}

const DATA: &str = r#"game T
- start ROOM
- LOOTS POOL all

include lib/std.rlml

settings
- style ascii
- language fi

component LOOTS
- items collection 3

component ENCHANT
- level number

deck POOL
- COIN 2
- GEM ENCHANT 1d4

deck BAG shuffled
- COIN
- GEM
- RING

table DROP 1d6
- 1..3 COIN
- 4..6 none

entity COIN
- STD.ITEM

entity GEM extends COIN
- ENCHANT 0

entity RING extends GEM
- drop STD.ITEM

entity GOBLIN
- STD.HP now 4
- STD.PACK items BAG 2

map ROOM

```
#.g.#
```

legend:
- # WALL
- . FLOOR as START
- g FLOOR with GOBLIN STD.HP now 2
"#;

#[test]
fn instances_from_data() {
    let f = files(&[("game.rlml", DATA)]);
    let m = model(&f);
    let w = World::new_game(&m, 11).unwrap();
    // inheritance and `drop` (D 5.2)
    let ring = w.spawn_probe("RING");
    assert!(
        ring.iter().any(|c| c == "ENCHANT") && !ring.iter().any(|c| c == "STD.ITEM"),
        "{ring:?}"
    );
    // `game`'s collection drawn whole from a deck: COIN ×2 and GEM, cut to 3 slots
    let loot = w.s.members(rlml_core::rt::world::GAME, "LOOTS", "items");
    let kinds: Vec<&str> = loot.iter().map(|&e| w.s.get(e).kind.as_str()).collect();
    assert_eq!(kinds, ["COIN", "COIN", "GEM"]);
    let gem = loot[2];
    assert!(
        matches!(field(&w, gem, "ENCHANT", "level"), Value::Number(1..=4)),
        "a dice override is rolled per instance"
    );
    // a legend override applies before defaults: `max default now` follows it (M 3.2)
    let goblin = (0..w.s.entities.len())
        .find(|&e| w.s.get(e).kind == "GOBLIN")
        .unwrap();
    assert_eq!(field(&w, goblin, "STD.HP", "now"), &Value::Number(2));
    assert_eq!(field(&w, goblin, "STD.HP", "max"), &Value::Number(2));
    // the goblin's pack: two cards from a shuffled shared deck, members created first
    let pack = w.s.members(goblin, "STD.PACK", "items");
    assert_eq!(pack.len(), 2);
    assert!(
        w.created.iter().position(|e| *e == pack[0]) < w.created.iter().position(|e| *e == goblin)
    );
    assert_eq!(
        w.s.deck("BAG").unwrap().draw.len(),
        1,
        "the shared deck lost two cards"
    );
    assert_eq!(
        w.s.maps[0].label("START").len(),
        2,
        "a label group in reading order"
    );
}

trait Probe {
    fn spawn_probe(&self, kind: &str) -> Vec<String>;
}

impl Probe for World<'_> {
    /// The component names an instance of `kind` gets, from a copy.
    fn spawn_probe(&self, kind: &str) -> Vec<String> {
        let mut w = self.clone();
        let e = w.spawn(kind, &[], Place::Nowhere).unwrap();
        w.s.get(e)
            .components
            .iter()
            .map(|c| c.name.clone())
            .collect()
    }
}

// ---- the interpreter (R3) ----

use rlml_core::rt::eval::Outcome;
use rlml_core::rt::value::CommandValue;

fn started(m: &Model) -> World<'_> {
    let mut w = World::new_game(m, 7).unwrap();
    w.begin().unwrap();
    w
}

fn player(w: &World) -> usize {
    w.s.player.expect("`begin` made a player")
}

fn cmd(name: &str) -> CommandValue {
    CommandValue {
        name: name.into(),
        args: vec![],
    }
}

fn at(w: &World, e: usize) -> (i32, i32) {
    let p = w.s.at(e).unwrap();
    (p.x, p.y)
}

fn put(w: &mut World, e: usize, (x, y): (i32, i32)) {
    let map = w.s.at(e).unwrap().map;
    w.s.get_mut(e).place = Place::Map(Pos { map, x, y });
}

fn kinds(w: &World, kind: &str) -> Vec<usize> {
    (0..w.s.entities.len())
        .filter(|&e| w.s.get(e).kind == kind && w.s.get(e).alive)
        .collect()
}

fn log_texts(w: &World) -> Vec<String> {
    w.log
        .iter()
        .map(|l| w.text("fi", &l.key, &l.args))
        .collect()
}

#[test]
fn begin_spawns_the_player() {
    let f = mini();
    let m = model(&f);
    let w = started(&m);
    let p = player(&w);
    assert_eq!(w.s.get(p).kind, "HERO", "`PLAYER HERO` in the game block");
    assert_eq!(
        at(&w, p),
        cells_of(&f.game["maps/caves.rlml"], "CAVE_A", '@')[0]
    );
    assert_eq!(
        w.s.wake_of(p).unwrap().at,
        0,
        "`control` wakes the player now (M 5.1)"
    );
    assert_eq!(
        field(&w, p, "STD.HP", "now"),
        &Value::Number(10),
        "inherited from STD.DEFAULT.PLAYER"
    );
    assert!(w.created.is_empty());
}

#[test]
fn walking_and_walls() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let (x, y) = at(&w, p);
    assert_eq!(
        w.start_command(p, &cmd("STD.MOVE.EAST")).unwrap(),
        Outcome::Done { cost: 120 }
    );
    assert_eq!(at(&w, p), (x + 1, y));
    assert_eq!(
        w.sounds.last().map(|s| s.kind.as_str()),
        Some("STD.SOUND.STEP"),
        "a step makes a sound (STD 5)"
    );
    w.start_command(p, &cmd("STD.MOVE.WEST")).unwrap();
    w.start_command(p, &cmd("STD.MOVE.WEST")).unwrap();
    assert_eq!(at(&w, p), (x - 1, y));
    assert_eq!(
        w.start_command(p, &cmd("STD.MOVE.WEST")).unwrap(),
        Outcome::Failed { waited: false },
        "a wall: the command fails and takes no time"
    );
    assert_eq!(at(&w, p), (x - 1, y));
}

#[test]
fn sneaking_waits() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    assert_eq!(
        w.start_command(p, &cmd("STD.SNEAK")).unwrap(),
        Outcome::Done { cost: 0 }
    );
    let Outcome::Waiting { delay, state } = w.start_command(p, &cmd("STD.MOVE.EAST")).unwrap()
    else {
        panic!("`wait 120` while sneaking")
    };
    assert_eq!(delay, 120);
    let before = at(&w, p);
    assert_eq!(
        w.continue_command(p, *state, true).unwrap(),
        Outcome::Done { cost: 120 }
    );
    assert_eq!(
        at(&w, p),
        (before.0 + 1, before.1),
        "the step happens after the wait"
    );
    assert_eq!(
        w.sounds.last().map(|s| s.kind.as_str()),
        Some("STD.SOUND.SNEAK")
    );
}

#[test]
fn a_rat_bites_until_the_player_dies() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let rat = kinds(&w, "RAT")[0];
    let (x, y) = at(&w, p);
    put(&mut w, rat, (x + 1, y));
    let attack = CommandValue {
        name: "STD.ATTACK".into(),
        args: vec![(None, Value::Entity(p))],
    };
    assert_eq!(
        w.start_command(rat, &attack).unwrap(),
        Outcome::Done { cost: 120 }
    );
    let hp = |w: &World| field(w, p, "STD.HP", "now").as_number().unwrap();
    assert!((8..=9).contains(&hp(&w)), "1d2 damage: {}", hp(&w));
    let first = &log_texts(&w)[0];
    assert!(
        first == "Otat 1 vahinkoa." || first == "Otat 2 vahinkoa.",
        "{first}"
    );
    for _ in 0..20 {
        if !w.s.get(p).alive {
            break;
        }
        w.start_command(rat, &attack).unwrap();
    }
    assert!(!w.s.get(p).alive, "DEATH destroys the player too (STD 8)");
    // DIED is sent inside HIT's `on` phase, so its messages come before the
    // hit's own `after` message, which sees the dead handle (STD 8)
    let log = log_texts(&w);
    let n = log.len();
    assert_eq!(log[n - 2], "Kuolet.");
    assert!(log[n - 1].starts_with("Otat "), "{log:?}");
    assert_eq!(
        w.s.player,
        Some(p),
        "`player` stays the dead handle (M 6.1.2)"
    );
}

#[test]
fn bumping_a_rat_attacks_it() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let rat = kinds(&w, "RAT")[0];
    let (x, y) = at(&w, p);
    put(&mut w, rat, (x + 1, y));
    // the rat's attitude to the player is 50 − |−100 − 0| = −50: enemies (STD 7)
    assert_eq!(
        w.start_command(p, &cmd("STD.MOVE.EAST")).unwrap(),
        Outcome::Done { cost: 120 },
        "the attack's cost"
    );
    assert_eq!(at(&w, p), (x, y), "a bump does not move");
    let hp = field(&w, rat, "STD.HP", "now").as_number().unwrap();
    assert!(hp < 3);
    assert_eq!(
        log_texts(&w),
        [format!("rotta ottaa {} vahinkoa.", 3 - hp)],
        "the player sees the rat next to it"
    );
}

#[test]
fn stairs_travel_at_the_action_end() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let caves = &f.game["maps/caves.rlml"];
    let down = cells_of(caves, "CAVE_A", '>')[0];
    put(&mut w, p, down);
    assert_eq!(
        w.start_command(p, &cmd("STD.TAKE_EXIT")).unwrap(),
        Outcome::Done { cost: 120 }
    );
    assert_eq!(
        at(&w, p),
        down,
        "the move waits for the action's end (M 6.7)"
    );
    assert_eq!(w.s.maps.len(), 2, "the target map loads at the call");
    w.end_action().unwrap();
    w.apply_switch();
    let to = w.s.at(p).unwrap();
    assert_eq!(w.s.maps[to.map].name, "CAVE_B");
    assert_eq!(
        (to.x, to.y),
        cells_of(caves, "CAVE_B", '<')[0],
        "arrives at `START` on the up stairs"
    );
    assert!(
        w.s.maps[0].frozen_at.is_some(),
        "the map left behind is frozen (M 6.1.8)"
    );
    assert_eq!(w.s.area_map(), Some(to.map));
}

#[test]
fn texts_fill_placeholders() {
    let f = mini();
    let m = model(&f);
    let w = started(&m);
    let rat = kinds(&w, "RAT")[0];
    assert_eq!(
        w.text(
            "fi",
            "STD.MESSAGE.COMBAT.HIT",
            &[
                ("TARGET".into(), Value::Entity(rat)),
                ("AMOUNT".into(), Value::Number(2))
            ]
        ),
        "rotta ottaa 2 vahinkoa."
    );
    assert_eq!(
        w.text("fi", "NO.SUCH.KEY", &[]),
        "NO.SUCH.KEY",
        "a missing text shows as its key (M 7.3)"
    );
    let hero = player(&w);
    assert_eq!(
        w.text(
            "fi",
            "STD.MESSAGE.COMBAT.DIED",
            &[("VICTIM".into(), Value::Entity(hero))]
        ),
        "sinä kuolee.",
        "HERO.NAME"
    );
}

// ---- the scheduler (R4) ----

use rlml_core::rt::run::{Runner, Status};

const SCHED: &str = r#"game T
- start ROOM
- COUNTER

include lib/std.rlml

settings
- style ascii
- language fi

component COUNTER
- turns number
- player_wakes number
- slow_done number

entity BOT
- ai behavior IDLER
- TICKS

entity FAST extends BOT
- movement speed 20

entity FAILING extends BOT
- ai behavior FAILER

map ROOM

```
#@bfx#
```

legend:
- # WALL
- @ FLOOR as START
- b FLOOR with BOT
- f FLOOR with FAST
- x FLOOR with FAILING

```roguescript
component TICKS(n: number = 0):
    on wake():
        self.TICKS.n += 1

ai IDLER:
    return STD.WAIT()

command NOPE() cost 60:
    return false

ai FAILER:
    return NOPE()

command SLOWLY() cost 60:
    wait 120
    game.COUNTER.slow_done += 1

on turn() as COUNT_TURNS:
    game.COUNTER.turns += 1

on wake(who) as COUNT_PLAYER when who == player:
    game.COUNTER.player_wakes += 1
```
"#;

fn counter(w: &World, f: &str) -> i64 {
    w.s.game
        .components
        .iter()
        .find(|c| c.name == "COUNTER")
        .unwrap()
        .get(f)
        .unwrap()
        .as_number()
        .unwrap()
}

fn ticks(w: &World, kind: &str) -> i64 {
    let e = kinds(w, kind)[0];
    field(w, e, "TICKS", "n").as_number().unwrap()
}

#[test]
fn rounds_wakes_and_speed() {
    let f = files(&[("game.rlml", SCHED)]);
    let m = model(&f);
    let mut r = Runner::new(started(&m));
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.w.s.game.time, 0, "the player acts first, at 0 (M 5.1)");
    assert_eq!(counter(&r.w, "player_wakes"), 1);
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.w.s.game.time, 120);
    assert_eq!(
        counter(&r.w, "turns"),
        1,
        "the round at 120, none at 0 (M 6.1.4)"
    );
    // at 120 the player's wake (scheduled at 0) comes before the fast
    // one's (scheduled at 60): the sequence number decides (M 6.1.2)
    assert_eq!(ticks(&r.w, "FAST"), 1);
    assert_eq!(ticks(&r.w, "BOT"), 1);
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.w.s.game.time, 240);
    assert_eq!(
        ticks(&r.w, "FAST"),
        3,
        "speed 20 wakes at 60, 120 and 180 (M 6.1.3)"
    );
    assert_eq!(ticks(&r.w, "BOT"), 2);
    // an ai's failure loses the turn: the default delay, not its cost 60 (M 6.1.5)
    let failing = kinds(&r.w, "FAILING")[0];
    assert_eq!(r.w.s.wake_of(failing).unwrap().at, 360);
    assert_eq!(counter(&r.w, "player_wakes"), 3);
    assert_eq!(counter(&r.w, "turns"), 2);
}

#[test]
fn the_players_failure_and_free_actions_take_no_time() {
    let f = files(&[("game.rlml", SCHED)]);
    let m = model(&f);
    let mut r = Runner::new(started(&m));
    r.run(0).unwrap();
    assert!(!r.player(&cmd("NOPE")).unwrap(), "the command failed");
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.w.s.game.time, 0, "no time went by");
    assert!(r.player(&cmd("STD.SNEAK")).unwrap(), "`cost 0`");
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.w.s.game.time, 0);
    assert_eq!(
        counter(&r.w, "player_wakes"),
        1,
        "no new `wake` for the same turn"
    );
}

#[test]
fn a_waiting_command_goes_on_by_itself() {
    let f = files(&[("game.rlml", SCHED)]);
    let m = model(&f);
    let mut r = Runner::new(started(&m));
    r.run(0).unwrap();
    assert!(r.player(&cmd("SLOWLY")).unwrap());
    assert_eq!(counter(&r.w, "slow_done"), 0);
    assert_eq!(
        r.run(0).unwrap(),
        Status::Input,
        "no input while the command waits (M 6.1.6)"
    );
    assert_eq!(counter(&r.w, "slow_done"), 1);
    assert_eq!(r.w.s.game.time, 180, "wait 120, then the cost 60");
    assert_eq!(
        counter(&r.w, "player_wakes"),
        3,
        "the continuation is a wake too (M 6.1.6)"
    );
}

#[test]
fn the_world_goes_on_without_a_player() {
    let f = files(&[("game.rlml", SCHED)]);
    let m = model(&f);
    let mut r = Runner::new(started(&m));
    r.run(0).unwrap();
    let p = r.w.s.player.unwrap();
    let env =
        rlml_core::rt::eval::Env::new(rlml_core::rt::eval::BodyKind::Handler, "test", None, "test");
    r.w.destroy(p, &env).unwrap();
    assert_eq!(r.run(3).unwrap(), Status::NoPlayer { rounds: 3 });
    assert_eq!(counter(&r.w, "turns"), 3);
    assert!(ticks(&r.w, "BOT") >= 3, "the others act (M 6.1.2)");
}

// ---- the senses (R5) ----

/// Runs the player's commands, one per turn, and gives the runner.
fn play<'m>(m: &'m Model, setup: impl FnOnce(&mut World), cmds: &[&str]) -> Runner<'m> {
    let mut w = World::new_game(m, 7).unwrap();
    w.begin().unwrap();
    setup(&mut w);
    let mut r = Runner::new(w);
    for c in cmds {
        if r.run(0).unwrap() != Status::Input {
            break;
        }
        r.player(&cmd(c)).unwrap();
    }
    r
}

#[test]
fn in_the_dark_the_player_sees_only_next_to_it() {
    let mut f = mini();
    let g = f.game.get_mut("game.rlml").unwrap();
    *g = g.replace("- default blocks none lit", "- default blocks none");
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let view = w.field_of_view(p).unwrap();
    let (x, y) = at(&w, p);
    assert_eq!(view.len(), 9, "no `lit` tiles: only `dark` 1 (M 7.2)");
    assert!(
        view.iter()
            .all(|(vx, vy)| (vx - x).abs() <= 1 && (vy - y).abs() <= 1)
    );
    let far = Pos {
        map: 0,
        x: x + 2,
        y,
    };
    assert!(!w.sees(p, &[far]));
}

#[test]
fn the_minigame_caves_are_lit() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let at = w.s.at(p).unwrap();
    assert!(
        w.field_of_view(p).unwrap().len() > 9,
        "`default … lit`: the player's radius 8"
    );
    assert!(w.sees(p, &[Pos { y: at.y + 3, ..at }]));
}

#[test]
fn a_lit_map_shows_the_room() {
    let lit = format!("{DATA}\ntiles\n- default lit\n- WALL blocks move sight\n");
    let f = files(&[("game.rlml", &lit)]);
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let goblin = kinds(&w, "GOBLIN")[0];
    let gp = w.s.at(goblin).unwrap();
    assert!(w.sees(p, &[gp]), "`default lit`: radius 8 in light");
}

#[test]
fn a_rat_hears_steps_and_hunts() {
    let f = mini();
    let m = model(&f);
    let mut r = play(
        &m,
        |w| {
            // one rat three floor cells south of the player, the others gone
            let p = w.s.player.unwrap();
            let at = w.s.at(p).unwrap();
            let rats = kinds(w, "RAT");
            w.s.get_mut(rats[0]).place = Place::Map(Pos { y: at.y + 3, ..at });
            for &other in &rats[1..] {
                w.s.get_mut(other).alive = false;
            }
        },
        // a step south: the rat, two cells away, hears it at level 1 (M 6.8)
        &[
            "STD.MOVE.SOUTH",
            "STD.WAIT",
            "STD.WAIT",
            "STD.WAIT",
            "STD.WAIT",
        ],
    );
    let p = r.w.s.player.unwrap();
    let rat = kinds(&r.w, "RAT")[0];
    assert_eq!(
        r.w.s.at(rat).unwrap().distance(r.w.s.at(p).unwrap()),
        1,
        "the rat came next to the player"
    );
    assert!(
        field(&r.w, p, "STD.HP", "now").as_number().unwrap() < 10,
        "and bit: {:?}",
        log_texts(&r.w)
    );
    assert!(
        r.w.heard.contains_key(&rat),
        "the rat listened at its wake (M 6.8)"
    );
    let _ = r.run(0);
}

#[test]
fn the_rat_hears_the_step_and_its_own_sounds_mask() {
    let f = mini();
    let m = model(&f);
    let mut w = started(&m);
    let p = player(&w);
    let rat = kinds(&w, "RAT")[0];
    let at = w.s.at(p).unwrap();
    w.s.get_mut(rat).place = Place::Map(Pos { x: at.x + 2, ..at });
    w.listen(rat);
    w.start_command(p, &cmd("STD.MOVE.EAST")).unwrap();
    let heard = w.listen(rat);
    assert_eq!(heard.len(), 1);
    assert_eq!(
        (heard[0].kind.as_str(), heard[0].level, heard[0].source),
        ("STD.SOUND.STEP", 2, Some(p)),
        "level 3, one step away"
    );
    assert!(
        w.listen(rat).is_empty(),
        "a sound is heard in one wake interval"
    );
}

#[test]
fn routes_go_around_walls() {
    let f = mini();
    let m = model(&f);
    let w = started(&m);
    let p = player(&w);
    let from = w.s.at(p).unwrap();
    let caves = &f.game["maps/caves.rlml"];
    let (dx, dy) = cells_of(caves, "CAVE_A", '>')[0];
    let route = w.route(
        from,
        &[Pos {
            map: 0,
            x: dx,
            y: dy,
        }],
        Some(p),
    );
    assert_eq!(
        route.last(),
        Some(&Pos {
            map: 0,
            x: dx,
            y: dy
        })
    );
    assert!(
        route.windows(2).all(|s| s[0].distance(s[1]) == 1),
        "one step at a time"
    );
    assert!(
        route.iter().all(|c| !w.blocks_tiles(*c, "move", Some(p))),
        "never through a wall"
    );
    assert_eq!(
        w.route(
            from,
            &[Pos {
                map: 0,
                x: dx,
                y: dy
            }],
            Some(p)
        ),
        route,
        "the same route every time"
    );
}

#[test]
fn a_whole_run_is_reproducible() {
    let f = mini();
    let m = model(&f);
    let keys = [
        "STD.MOVE.EAST",
        "STD.MOVE.EAST",
        "STD.WAIT",
        "STD.MOVE.SOUTH",
        "STD.WAIT",
        "STD.MOVE.EAST",
        "STD.WAIT",
        "STD.WAIT",
    ];
    let a = play(&m, |_| {}, &keys);
    let b = play(&m, |_| {}, &keys);
    assert_eq!(a.w.s, b.w.s);
    assert_eq!(a.w.log, b.w.log);
    assert!(a.w.s.game.time > 0);
}

// ---- golden transcripts (R6) ----

/// Plays keys from seed 7 and compares the transcript with
/// `tests/golden/NAME.txt`; `RLML_UPDATE_GOLDEN=1` writes it instead.
fn golden(name: &str, keys: &str) {
    golden_of(mini(), name, keys)
}

/// The group example (esimerkit/ryhma) with the standard library.
fn ryhma() -> MemFiles {
    let mut f = files(&[]);
    let game = repo().join("esimerkit/ryhma");
    read_tree(&game, &game, &mut f.game);
    f
}

fn golden_of(f: MemFiles, name: &str, keys: &str) {
    golden_choice_of(f, name, None, keys)
}

/// `golden_of` for a game started by its `title` menu's item `choice`
/// (`game.choice`, D 3.3).
fn golden_choice_of(f: MemFiles, name: &str, choice: Option<&str>, keys: &str) {
    let m = model(&f);
    let keys: Vec<&str> = keys.split_whitespace().collect();
    let got = rlml_core::rt::play::transcript_choice(&m, 7, choice, &keys).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.txt"));
    if std::env::var_os("RLML_UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("no {}; run with RLML_UPDATE_GOLDEN=1", path.display()));
    if got != want {
        let line = got
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "{name}: the transcript differs from line {}:\n got:  {:?}\n want: {:?}",
            line + 1,
            got.lines().nth(line),
            want.lines().nth(line)
        );
    }
    replays_the_same(&m, choice, &keys);
    saves_at_every_turn(&m, choice, &keys);
}

/// At every input wait the game is saved as text, read back and loaded,
/// and the rest of the keys give the same game as without the save
/// (M 5.2). A foreground scene cannot be saved, so a cut inside one is
/// skipped.
fn saves_at_every_turn(m: &Model, choice: Option<&str>, keys: &[&str]) {
    use rlml_core::rt::play::Session;
    use rlml_core::rt::save::Save;
    let mut whole = Session::start_choice(m, 7, choice).unwrap();
    for k in keys {
        whole.press(k).unwrap();
    }
    for cut in 0..=keys.len() {
        let mut s = Session::start_choice(m, 7, choice).unwrap();
        for k in &keys[..cut] {
            s.press(k).unwrap();
        }
        if s.r.in_scene() {
            continue;
        }
        let save = s.r.save();
        let text = save.write();
        let read = Save::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert!(read == save, "the save reads back as written (cut {cut})");
        assert_eq!(read.write(), text);
        s.r = Runner::load(m, &read).unwrap();
        s.r.run(0).unwrap();
        for k in &keys[cut..] {
            s.press(k).unwrap();
        }
        assert!(
            s.r.w.s == whole.r.w.s,
            "saved and loaded after key {cut}, the game went otherwise"
        );
        assert_eq!(s.r.w.rng, whole.r.w.rng, "cut {cut}");
        assert_eq!(s.r.w.log, whole.r.w.log, "cut {cut}");
    }
}

/// The keys' input log, written and read back, replays to the same game:
/// state, stream, messages and the log itself (M 4.4).
fn replays_the_same(m: &Model, choice: Option<&str>, keys: &[&str]) {
    use rlml_core::rt::input::{Act, InputLog, Replay};
    let mut s = rlml_core::rt::play::Session::start_choice(m, 7, choice).unwrap();
    for k in keys {
        s.press(k).unwrap();
    }
    let log = s.r.input_log();
    let text = log.write().unwrap();
    let read = InputLog::read(&text).unwrap();
    assert_eq!(read, log, "the log reads back as written");
    let r = Replay::run(m, &read).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(r.w.s.game.time, s.r.w.s.game.time, "{text}");
    assert!(r.w.s == s.r.w.s, "the replayed state differs\n{text}");
    assert_eq!(r.w.rng, s.r.w.rng);
    assert_eq!(r.w.log, s.r.w.log);
    let rows: Vec<_> = log
        .rows
        .iter()
        .filter(|row| row.act != Act::End)
        .cloned()
        .collect();
    assert_eq!(r.inputs.rows, rows, "the replay writes the same log");
}

#[test]
fn golden_walk_into_a_wall() {
    golden("walk_into_a_wall", "l l l");
}

#[test]
fn golden_a_rat_kills_the_waiting_player() {
    golden("rat_kills_player", "s s s s s s s s s s s s");
}

#[test]
fn golden_the_player_kills_a_rat() {
    golden("player_kills_rat", "s s s j h h");
}

#[test]
fn golden_stairs_down_and_back() {
    golden(
        "stairs_down_and_back",
        "s s s j h j j j l l l l l l l k k l l s <",
    );
}

// ---- seats (M 6.1.10) ----

const SEATS: &str = r#"game T
- start ROOM
- seats 1..2

include lib/std.rlml

settings
- style ascii
- language fi

entity HERO
- blocks move
- sight radius 2
- WAKES

entity BUDDY extends HERO
- seat 2

map ROOM

```
#A.C........B#
```

legend:
- # WALL
- A FLOOR as START
- B FLOOR as P2
- C FLOOR as P3
- . FLOOR

```roguescript
override on begin() as STD.SPAWN_PLAYER:
    for n in seats():
        if n == 1:
            control(spawn(HERO, at: label(START)), seat: 1)
        else:
            control(spawn(HERO, at: label(P2)), seat: n)

component WAKES(n: number = 0):
    on wake():
        self.WAKES.n += 1

command NOPE() cost 60:
    return false

command TO_SEAT_2() cost 0:
    add(actor, seat(n: 2))

command ADOPT() cost 0:
    add(spawn(HERO, at: label(P3)), seat(n: 1))

command TO_FRIEND() cost 0:
    for e in members(seat_of(actor)) where it != actor:
        control(e)
```
"#;

fn seats_game<'m>(m: &'m Model, seats: u8, setup: impl FnOnce(&mut World)) -> Runner<'m> {
    let mut w = World::new_game_seats(m, 7, Some(seats)).unwrap();
    w.begin().unwrap();
    setup(&mut w);
    Runner::new(w)
}

/// A second member for seat 1 at `P3`, without `ai`; seat 1's first
/// member stays the controlled one.
fn second_member(w: &mut World) -> usize {
    let first = w.s.active(1).unwrap();
    let at = w.s.maps[0].label("P3")[0];
    let c = w
        .spawn(
            "HERO",
            &[],
            Place::Map(Pos {
                map: 0,
                x: at.0,
                y: at.1,
            }),
        )
        .unwrap();
    w.control(c, Some(1));
    w.control(first, None);
    let now = w.s.game.time;
    w.s.schedule(c, now);
    c
}

#[test]
fn two_seats_take_turns() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    assert_eq!(r.w.s.players(), [a, b], "`players` by seat (M 6.1.10)");
    assert_eq!((r.w.s.seat_of(a), r.w.s.seat_of(b)), (Some(1), Some(2)));
    assert!(
        r.w.s.get(b).has("seat"),
        "the engine component `seat` (D 5.3)"
    );
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.awaiting(), r.w.s.player, r.w.s.game.time),
        (Some(1), Some(a), 0)
    );
    assert!(
        r.input(2, &cmd("STD.WAIT")).is_err(),
        "seat 2 has no turn now"
    );
    assert!(r.input(1, &cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.awaiting(), r.w.s.player, r.w.s.game.time),
        (Some(2), Some(b), 0),
        "both members act at 0 (M 5.1)"
    );
    assert!(r.input(2, &cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!((r.awaiting(), r.w.s.game.time), (Some(1), 120));
}

#[test]
fn one_seat_is_the_old_game() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 1, |_| {});
    assert_eq!(r.w.s.seats.len(), 1, "the lower bound joins");
    r.run(0).unwrap();
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!((r.awaiting(), r.w.s.game.time), (Some(1), 120));
}

#[test]
fn the_other_member_rests_with_party_switch() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut c = 0;
    let mut r = seats_game(&m, 1, |w| c = second_member(w));
    let a = r.w.s.active(1).unwrap();
    assert_eq!(r.w.s.seat_members(1), [a, c]);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.w.s.player, Some(a));
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    // `c` has no `ai`: it rests for the default cost and stays in the queue
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!((r.w.s.player, r.w.s.game.time), (Some(a), 120));
    assert_eq!(
        r.w.s.wake_of(c).unwrap().at,
        120,
        "a member without `ai` rests (M 6.1.10)"
    );
}

#[test]
fn switching_gives_no_free_turns() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut c = 0;
    let mut r = seats_game(&m, 1, |w| c = second_member(w));
    let a = r.w.s.active(1).unwrap();
    r.run(0).unwrap();
    assert!(r.player(&cmd("TO_FRIEND")).unwrap(), "a free switch");
    assert_eq!(r.w.s.active(1), Some(c));
    // `c` acts on its own wake at 0; `a` goes on as another member, resting
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!((r.w.s.player, r.w.s.game.time), (Some(c), 0));
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.w.s.player, r.w.s.game.time),
        (Some(c), 120),
        "one turn each in a round"
    );
    // `a` kept its place in each moment: it rested first at 0 and at 120,
    // one turn a round, so the switch cost it its turn and no more
    assert_eq!(
        r.w.s.wake_of(a).unwrap().at,
        240,
        "the switch cost `a` its turn, no more and no less"
    );
}

#[test]
fn every_member_takes_input_with_party_each() {
    let f = files(&[(
        "game.rlml",
        &SEATS.replace("- seats 1..2", "- seats 1..2\n- party each"),
    )]);
    let m = model(&f);
    let mut c = 0;
    let mut r = seats_game(&m, 1, |w| c = second_member(w));
    let a = r.w.s.active(1).unwrap();
    r.run(0).unwrap();
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.w.s.player, r.w.s.active(1), r.w.s.game.time),
        (Some(c), Some(c), 0)
    );
    assert!(r.player(&cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!((r.w.s.player, r.w.s.game.time), (Some(a), 120));
}

#[test]
fn control_moves_when_the_controlled_member_has_no_wake() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut c = 0;
    let mut r = seats_game(&m, 1, |w| c = second_member(w));
    let a = r.w.s.active(1).unwrap();
    r.w.s.unschedule(a);
    assert_eq!(
        r.run(0).unwrap(),
        Status::Input,
        "a paralysed member does not stall the game"
    );
    assert_eq!((r.w.s.player, r.w.s.active(1)), (Some(c), Some(c)));
}

#[test]
fn the_world_goes_on_when_every_seat_is_empty() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    r.run(0).unwrap();
    let env =
        rlml_core::rt::eval::Env::new(rlml_core::rt::eval::BodyKind::Handler, "test", None, "test");
    let a = r.w.s.active(1).unwrap();
    r.w.destroy(a, &env).unwrap();
    assert_eq!(r.run(0).unwrap(), Status::Input, "seat 2 still plays");
    assert_eq!(r.awaiting(), Some(2));
    let b = r.w.s.active(2).unwrap();
    r.w.destroy(b, &env).unwrap();
    assert_eq!(r.run(2).unwrap(), Status::NoPlayer { rounds: 2 });
    assert_eq!(
        r.w.s.seat_of(a),
        Some(1),
        "a dead member keeps its seat for `seat_of`"
    );
    assert!(r.w.s.players().is_empty());
}

#[test]
fn the_shared_view_is_the_union() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    let va = r.w.field_of_view(a).unwrap();
    let vb = r.w.field_of_view(b).unwrap();
    let shared = r.w.player_view(0);
    assert!(
        va.is_subset(&shared) && vb.is_subset(&shared),
        "every member's view (M 7.2)"
    );
    assert_eq!(shared.len(), va.union(&vb).count());
    let (bx, by) = at(&r.w, b);
    assert!(!va.contains(&(bx, by)));
    assert!(
        r.w.in_view(&[Pos {
            map: 0,
            x: bx,
            y: by
        }]),
        "`in_view` sees what any member sees"
    );
    assert!(
        !r.w.sees(
            a,
            &[Pos {
                map: 0,
                x: bx,
                y: by
            }]
        ),
        "`sees` stays one member's"
    );
    // the runner keeps the shared view whenever it stops (M 7.2)
    assert_eq!(r.run(0).unwrap(), Status::Input);
    let env =
        rlml_core::rt::eval::Env::new(rlml_core::rt::eval::BodyKind::Handler, "test", None, "test");
    r.w.destroy(a, &env).unwrap();
    r.w.destroy(b, &env).unwrap();
    assert!(
        r.w.in_view(&[Pos {
            map: 0,
            x: bx,
            y: by
        }]),
        "the last shared view stays"
    );
}

#[test]
fn control_needs_a_joined_seat() {
    let f = files(&[(
        "game.rlml",
        &SEATS.replace("seat: n)", "seat: 2)").replace(
            "control(spawn(HERO, at: label(START)), seat: 1)",
            "control(spawn(HERO, at: label(START)), seat: 2)",
        ),
    )]);
    let m = model(&f);
    let mut w = World::new_game_seats(&m, 7, Some(1)).unwrap();
    let e = w.begin().unwrap_err();
    assert!(e.contains("the seat is not joined"), "{e}");
}

#[test]
fn std_spawns_a_member_per_seat() {
    let mut f = mini();
    let g = f.game.get_mut("game.rlml").unwrap();
    *g = g.replace("- PLAYER HERO", "- PLAYER HERO\n- seats 1..2");
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    assert_eq!(
        r.w.s.players(),
        [a, b],
        "`SPAWN_PLAYER` makes one per seat (STD 8)"
    );
    assert_ne!(
        at(&r.w, a),
        at(&r.w, b),
        "on different cells around `game.at`"
    );
    assert_eq!(r.w.s.get(b).kind, "HERO");
    assert!(
        r.w.s.leash,
        "`leash` defaults to on with more than one seat (D 3.3)"
    );
    for _ in 0..6 {
        assert_eq!(r.run(0).unwrap(), Status::Input);
        r.player(&cmd("STD.WAIT")).unwrap();
    }
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.awaiting(), r.w.s.game.time),
        (Some(1), 360),
        "three rounds, both seats taking turns"
    );
}

fn wakes(w: &World, e: usize) -> i64 {
    field(w, e, "WAKES", "n").as_number().unwrap()
}

#[test]
fn a_kept_turn_sends_no_second_wake() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    r.run(0).unwrap();
    assert!(
        !r.input(1, &cmd("NOPE")).unwrap(),
        "a failure keeps the turn"
    );
    // the kept turn keeps its place: seat 1 is asked again before seat 2
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.awaiting(), r.w.s.game.time),
        (Some(1), 0),
        "asked again first (M 6.1.5)"
    );
    assert!(r.input(1, &cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(2));
    assert_eq!(
        (wakes(&r.w, a), wakes(&r.w, b)),
        (1, 1),
        "one `wake` per turn (M 6.1.5)"
    );
}

#[test]
fn the_leash_refuses_only_a_widening_step() {
    let layout = "\nlayout L\n\n```\nm\n```\n\nlegend:\n- m map size 6x3\n";
    let f = files(&[(
        "game.rlml",
        &format!(
            "{}{layout}",
            SEATS.replace("- seats 1..2", "- seats 1..2\n- leash on")
        ),
    )]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    assert_eq!(
        r.w.view_dims(),
        (6, 3),
        "the map area's size from the layout (M 7.1)"
    );
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    // spread wider than the limit 4: stepping toward the group is allowed
    let a_x = at(&r.w, a).0;
    r.run(0).unwrap();
    assert!(r.input(1, &cmd("STD.MOVE.EAST")).unwrap());
    assert_eq!(at(&r.w, a).0, a_x + 1, "a spread group can close up");
    // close together: a step that widens the box past the limit is refused
    r.w.s.get_mut(b).place = Place::Map(Pos { map: 0, x: 2, y: 0 });
    r.w.s.get_mut(a).place = Place::Map(Pos { map: 0, x: 5, y: 0 });
    r.run(0).unwrap();
    assert!(r.input(2, &cmd("STD.WAIT")).unwrap());
    r.run(0).unwrap();
    assert_eq!(r.awaiting(), Some(1));
    assert!(
        !r.input(1, &cmd("STD.MOVE.EAST")).unwrap(),
        "`LEASHED` (STD 5)"
    );
    assert_eq!(at(&r.w, a).0, 5);
}

#[test]
fn adding_seat_makes_a_member() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 1, |_| {});
    r.run(0).unwrap();
    assert!(r.player(&cmd("ADOPT")).unwrap());
    let c = kinds(&r.w, "HERO")
        .into_iter()
        .find(|&e| Some(e) != r.w.s.active(1))
        .unwrap();
    assert_eq!(
        r.w.s.seat_of(c),
        Some(1),
        "`add(e, seat(n: 1))` goes through the seat table"
    );
    assert_eq!(r.w.s.players().len(), 2);
}

#[test]
fn a_data_member_of_a_seat_not_joined_is_no_member() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    for (seats, member) in [(1, None), (2, Some(2))] {
        let mut w = World::new_game_seats(&m, 7, Some(seats)).unwrap();
        let e = w
            .spawn("BUDDY", &[], Place::Map(Pos { map: 0, x: 3, y: 0 }))
            .unwrap();
        assert_eq!(w.s.seat_of(e), member);
        assert_eq!(
            w.s.get(e).has("seat"),
            member.is_some(),
            "`has seat` agrees with `seat_of`"
        );
    }
}

#[test]
fn reversed_seats_without_the_checker_still_start() {
    let f = files(&[("game.rlml", &SEATS.replace("- seats 1..2", "- seats 3..1"))]);
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(r.has_errors(), "the checker refuses `seats 3..1`");
    let w = World::new_game_seats(&m, 7, None).unwrap();
    assert_eq!(w.s.seat_range, (1, 3), "the bounds in order");
    assert_eq!(w.s.seats.len(), 1, "the lower bound joins");
}

#[test]
fn a_new_wake_entry_gets_its_wake() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let a = r.w.s.active(1).unwrap();
    r.run(0).unwrap();
    assert!(!r.input(1, &cmd("NOPE")).unwrap(), "a kept turn");
    // the kept turn is taken away and a new one scheduled, as a move into a
    // collection and back would do
    r.w.s.unschedule(a);
    r.w.s.schedule(a, 0);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert!(r.input(2, &cmd("STD.WAIT")).unwrap());
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(1));
    assert_eq!(
        wakes(&r.w, a),
        2,
        "the new entry is a new turn with its own `wake`"
    );
}

#[test]
fn a_seat_field_is_read_only() {
    let f = files(&[(
        "game.rlml",
        &SEATS.replace(
            "command ADOPT() cost 0:",
            "command BAD() cost 0:\n    actor.seat.n = 2\n\ncommand ADOPT() cost 0:",
        ),
    )]);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        r.errors()
            .any(|d| d.to_string().contains("`actor.seat.n` is read-only")),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

#[test]
fn moving_the_controlled_member_to_another_seat() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    r.run(0).unwrap();
    assert!(r.input(1, &cmd("TO_SEAT_2")).unwrap());
    assert_eq!(
        (r.w.s.seat_of(a), r.w.s.active(1), r.w.s.active(2)),
        (Some(2), None, Some(b))
    );
    assert_eq!(r.w.s.players(), [b, a], "seat 2 in joining order");
    // the game goes on: seat 2's members take their turns
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(2));
}

#[test]
fn without_a_written_size_the_view_is_the_map() {
    let f = mini();
    let m = model(&f);
    let w = started(&m);
    let map = w.s.area_map().unwrap();
    assert_eq!(
        w.view_dims(),
        (w.s.maps[map].width, w.s.maps[map].height),
        "the minigame's map area has no cell size (M 7.1)"
    );
}

#[test]
fn a_border_takes_cells_from_the_view() {
    let layout =
        "\nlayout L\n\n```\nm\n```\n\nlegend:\n- m map size 10x6\n\npanels\n- map border single\n";
    let f = files(&[("game.rlml", &format!("{SEATS}{layout}"))]);
    let m = model(&f);
    let w = started(&m);
    assert_eq!(
        w.view_dims(),
        (8, 4),
        "inside the border, as on the screen (M 7.1)"
    );
}

#[test]
fn control_stays_on_the_seat_a_member_leaves() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut c = 0;
    let mut r = seats_game(&m, 2, |w| c = second_member(w));
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    r.run(0).unwrap();
    assert!(r.input(1, &cmd("TO_SEAT_2")).unwrap());
    assert_eq!(
        (r.w.s.active(1), r.w.s.active(2)),
        (Some(c), Some(b)),
        "seat 1's next member takes control"
    );
    assert_eq!(r.w.s.seat_of(a), Some(2));
    // the scheduler sets `player`: whoever waits for input is controlled
    assert_eq!(r.run(0).unwrap(), Status::Input);
    let n = r.awaiting().unwrap();
    assert_eq!(
        r.w.s.player,
        r.w.s.active(n),
        "`player` is the awaited seat's controlled member"
    );
}

#[test]
fn an_unjoined_seat_changes_nothing() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 1, |_| {});
    let a = r.w.s.active(1).unwrap();
    r.w.s.set_seat(a, Some(2));
    assert_eq!(
        (r.w.s.seat_of(a), r.w.s.active(1)),
        (Some(1), Some(a)),
        "seat 2 is not joined"
    );
    assert!(r.w.s.get(a).has("seat"));
}

#[test]
fn leaving_a_seat_keeps_the_player() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 1, |_| {});
    let a = r.w.s.active(1).unwrap();
    r.w.s.set_seat(a, None);
    assert_eq!(
        r.w.s.player,
        Some(a),
        "`remove(player, seat)` leaves `player` to the caller (M 6.1.10)"
    );
    assert_eq!(r.w.s.seat_of(a), None);
}

#[test]
fn a_dead_controlled_member_does_not_hold_a_seat() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    let env =
        rlml_core::rt::eval::Env::new(rlml_core::rt::eval::BodyKind::Handler, "test", None, "test");
    r.w.destroy(b, &env).unwrap();
    r.w.s.set_seat(a, Some(2));
    assert_eq!(
        r.w.s.active(2),
        Some(a),
        "seat 2 had no living controlled member"
    );
}

#[test]
fn the_view_and_the_screen_read_the_border_alike() {
    for (size, border, want) in [
        ("10x6", "single", (8, 4)),
        ("10x6", "thick", (10, 6)),
        ("10x6", "none", (10, 6)),
        ("2x1", "single", (2, 1)),
        ("2x2", "single", (0, 0)),
    ] {
        let layout = format!(
            "\nlayout L\n\n```\nm\n```\n\nlegend:\n- m map size {size}\n\npanels\n- map border {border}\n"
        );
        let f = files(&[("game.rlml", &format!("{SEATS}{layout}"))]);
        let (m, _) = rlml_core::check_game(&f, "game.rlml");
        assert_eq!(
            World::new(&m, 7).view_dims(),
            want,
            "size {size}, border {border}: an unknown style or a tiny area draws no border"
        );
    }
}

#[test]
fn a_controlled_member_leaving_hands_control_on() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    // leaving: seat 1's next member takes control and `player`
    let mut c = 0;
    let mut r = seats_game(&m, 1, |w| c = second_member(w));
    let a = r.w.s.active(1).unwrap();
    r.w.s.player = Some(a);
    r.w.s.set_seat(a, None);
    assert_eq!(
        r.w.s.active(1),
        Some(c),
        "one rule for leaving and moving (M 6.1.10)"
    );
    assert_eq!(
        r.w.s.player,
        Some(a),
        "`set_seat` leaves `player` to the scheduler"
    );
    // moving to a seat with a controlled member: not controlled there
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    r.w.s.set_seat(a, Some(2));
    assert_eq!(
        (r.w.s.active(1), r.w.s.active(2)),
        (None, Some(b)),
        "nobody is left on seat 1"
    );
}

#[test]
fn removing_the_players_seat_ends_its_turns() {
    let f = files(&[(
        "game.rlml",
        &SEATS.replace(
            "command ADOPT() cost 0:",
            "command UNSEAT() cost 0:\n    remove(actor, seat)\n\ncommand ADOPT() cost 0:",
        ),
    )]);
    let m = model(&f);
    let mut r = seats_game(&m, 1, |_| {});
    let a = r.w.s.active(1).unwrap();
    r.run(0).unwrap();
    assert!(r.player(&cmd("UNSEAT")).unwrap());
    assert_eq!(
        r.w.s.wake_of(a),
        None,
        "no `seat` and no `ai`: no longer an actor (M 6.1.10)"
    );
    assert_eq!(r.run(1).unwrap(), Status::NoPlayer { rounds: 1 });
}

#[test]
fn only_the_awaited_seat_gives_input() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 2, |_| {});
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    r.run(0).unwrap();
    assert!(
        r.input(1, &cmd("TO_SEAT_2")).unwrap(),
        "a free command moves `a` to seat 2"
    );
    assert!(
        r.input(2, &cmd("STD.WAIT")).is_err(),
        "no input before `run` chooses the turn"
    );
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(
        (r.awaiting(), r.w.s.player),
        (Some(2), Some(b)),
        "seat 2's controlled member, not `a`"
    );
    assert!(r.w.s.seat_of(a) == Some(2) && r.w.s.active(2) == Some(b));
}

#[test]
fn a_swapped_out_body_gets_no_wake() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = seats_game(&m, 1, |_| {});
    let a = r.w.s.active(1).unwrap();
    let at = r.w.s.maps[0].label("P3")[0];
    let golem =
        r.w.spawn(
            "HERO",
            &[],
            Place::Map(Pos {
                map: 0,
                x: at.0,
                y: at.1,
            }),
        )
        .unwrap();
    r.w.control(golem, None);
    assert_eq!(
        (r.w.s.seat_of(a), r.w.s.active(1), r.w.s.player),
        (None, Some(golem), Some(golem)),
        "a body swap (RS 10.1)"
    );
    r.w.s.schedule(golem, 0);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert!(r.input(1, &cmd("STD.WAIT")).unwrap());
    r.run(0).unwrap();
    assert_eq!(
        wakes(&r.w, a),
        0,
        "the old body is no actor: no `wake` (M 6.1.10)"
    );
}

#[test]
fn the_group_example() {
    let f = ryhma();
    let m = model(&f);
    let mut r = Runner::new(started(&m));
    let robin = kinds(&r.w, "ROBIN")[0];
    let heroes = kinds(&r.w, "HERO");
    assert_eq!(r.w.s.seats.len(), 2, "`seats 2..2`");
    assert_eq!(
        r.w.s.seat_members(1),
        [robin, heroes[0]],
        "Robin is a data member of seat 1 (D 5.3)"
    );
    assert_eq!(r.w.s.seat_members(2), [heroes[1]]);
    assert_eq!(r.w.view_dims(), (20, 8), "`- m map size 20x8`");
    assert!(r.w.s.leash);
    // seat 1 switches to Robin: free, and seat 2 plays next
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(1));
    assert!(r.player(&cmd("STD.SWITCH")).unwrap());
    assert_eq!(r.w.s.active(1), Some(robin));
    assert_eq!(r.run(0).unwrap(), Status::Input);
    assert_eq!(r.awaiting(), Some(2));
}

/// A generation example (RLML-generointi.md step 7) with the standard
/// library.
fn example(name: &str) -> MemFiles {
    let mut f = files(&[]);
    let game = repo().join("esimerkit").join(name);
    read_tree(&game, &game, &mut f.game);
    f
}

#[test]
fn golden_the_dungeon_example() {
    golden_of(example("luolasto"), "luolasto", "h h k k l l l j s s");
}

#[test]
fn golden_the_biome_example() {
    golden_of(example("biomit"), "biomit", "l k s");
}

#[test]
fn golden_the_group_example() {
    golden_of(ryhma(), "ryhma", "l d tab l . q . q");
}

// ---- the Adventure test (RLML-adventure.md) ----

/// The Adventure test (esimerkit/adventure) with the standard library.
fn adventure() -> MemFiles {
    let mut f = files(&[]);
    let game = repo().join("esimerkit/adventure");
    read_tree(&game, &game, &mut f.game);
    f
}

/// The Adventure as steps 1–4 knew it: the small world's ring without the
/// game's choice (step 5), and the chalice in the castle's hall.
fn adventure_step4() -> MemFiles {
    let mut f = adventure();
    let world = f.game.get_mut("logic/world.rlml").unwrap();
    *world = world.replace(
        "    if game.choice == GAME_1:\n        SETUP_GAME(1)\n    elif game.choice == GAME_3:\n        SETUP_GAME(3)\n    else:\n        SETUP_GAME(2)\n",
        "    game.SETUP.option = 1\n",
    );
    let gold = f.game.get_mut("maps/gold.rlml").unwrap();
    *gold = gold.replace("- c FLOOR\n", "- c FLOOR with CHALICE\n");
    let black = f.game.get_mut("maps/black.rlml").unwrap();
    *black = black.replace("- c FLOOR with CHALICE\n", "- c FLOOR\n");
    f
}

/// The Adventure of steps 2 and 3, without the bat and the magnet (step
/// 4): their tests follow one mechanic along a fixed path, which the bat's
/// and the magnet's moving of things would change.
fn adventure_step3() -> MemFiles {
    let mut f = adventure_step4();
    let map = f.game.get_mut("maps/gold.rlml").unwrap();
    *map = map
        .replace("- B FLOOR with BAT\n", "- B FLOOR\n")
        .replace("- m FLOOR with MAGNET\n", "- m FLOOR\n");
    f
}

/// The Adventure without its dragons, bat and magnet: the rooms' tests
/// walk the corridor, where the yellow dragon would hunt them.
fn adventure_calm() -> MemFiles {
    let mut f = adventure_step3();
    let map = f.game.get_mut("maps/gold.rlml").unwrap();
    *map = map.replace("- D FLOOR with DRAGON.YELLOW\n", "- D FLOOR\n");
    f
}

/// The player's room and cell.
fn room_of(w: &World) -> (String, i32, i32) {
    match w.s.get(player(w)).place {
        Place::Map(p) => (w.s.maps[p.map].name.clone(), p.x, p.y),
        _ => panic!("the player is off the map"),
    }
}

/// Step 1: the yellow castle, its hall and the corridor. An outward step
/// into a room's edge opening comes out at the same place of the
/// neighbour's opposite edge (`travel … align: true`, M 6.7), both ways
/// round the ring of three rooms.
#[test]
fn adventure_rooms_join_at_the_same_place_both_ways() {
    use rlml_core::rt::play::Session;
    let f = adventure_calm();
    let m = model(&f);
    let mut s = Session::start(&m, 7).unwrap();
    let mut go = |keys: &str| {
        for k in keys.split_whitespace() {
            s.press(k).unwrap();
        }
        room_of(&s.r.w)
    };
    let at = |room: &str, x: i32, y: i32| (room.to_string(), x, y);
    assert_eq!(go(""), at("ROOM.GOLD_CASTLE", 19, 9), "START");
    // south out of the castle, north back: column 19 is the opening's
    // second cell in both rooms
    assert_eq!(go("j j"), at("ROOM.GOLD_HALL", 19, 0));
    assert_eq!(go("j k"), at("ROOM.GOLD_CASTLE", 19, 11));
    assert_eq!(go("k j"), at("ROOM.GOLD_HALL", 19, 0), "no bounce back");
    // a step along the edge row is not outward
    assert_eq!(go("l"), at("ROOM.GOLD_HALL", 20, 0));
    // west round the ring: hall → corridor → hall, on row 5
    assert_eq!(go("j j j j j h"), at("ROOM.GOLD_HALL", 19, 5));
    let west = "h ".repeat(19);
    assert_eq!(go(&west), at("ROOM.CORRIDOR.EAST", 39, 5));
    let west = "h ".repeat(39);
    assert_eq!(go(&west), at("ROOM.GOLD_HALL", 39, 5));
    // and east round it, from the hall's east edge
    assert_eq!(go("h l"), at("ROOM.CORRIDOR.EAST", 0, 5));
    let east = "l ".repeat(39);
    assert_eq!(go(&east), at("ROOM.GOLD_HALL", 0, 5));
    // a diagonal step out comes in at the same index: row 4 is the
    // opening's first cell
    assert_eq!(go("l y"), at("ROOM.CORRIDOR.EAST", 39, 4));
}

/// Step 2's keys: the key to the gate, which rises in three rounds; the
/// key dropped; the chalice from the hall through the open gate into the
/// castle, which wins (RLML-adventure.md).
const ADVENTURE_CHALICE: &str = "j l l l l k h h h k . . . j l d j j j j j j h k k k k k k k k";

/// The held thing: an entity's kind and cell.
fn thing_at(w: &World, kind: &str) -> (String, i32, i32) {
    let e = (0..w.s.entities.len())
        .find(|&e| w.s.get(e).kind == kind)
        .unwrap_or_else(|| panic!("no {kind}"));
    match w.s.get(e).place {
        Place::Map(p) => (w.s.maps[p.map].name.clone(), p.x, p.y),
        _ => panic!("{kind} is off the map"),
    }
}

/// Step 2: an item is taken by stepping onto it and kept in front, in the
/// direction of the last step, through walls and from room to room; the key opens
/// the gate, and the chalice in the castle wins and ends the hurry.
#[test]
fn adventure_the_chalice_comes_home() {
    use rlml_core::rt::play::Session;
    let f = adventure_step3();
    let m = model(&f);
    let mut s = Session::start(&m, 7).unwrap();
    let at = |room: &str, x: i32, y: i32| (room.to_string(), x, y);
    let keys: Vec<&str> = ADVENTURE_CHALICE.split_whitespace().collect();
    let press = |s: &mut Session, from: usize, to: usize| {
        for k in &keys[from..to] {
            s.press(k).unwrap();
        }
    };
    // stepping north onto the key keeps it north of the player
    press(&mut s, 0, 6);
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_CASTLE", 23, 9));
    assert_eq!(thing_at(&s.r.w, "KEY.GOLD"), at("ROOM.GOLD_CASTLE", 23, 8));
    // the key in the gate raises it in three rounds
    press(&mut s, 6, 10);
    let castle = &s.r.w.s.maps[0];
    assert_eq!(castle.tile(0, 18, 7), Some("GATE.1"));
    press(&mut s, 10, 13);
    let castle = &s.r.w.s.maps[0];
    assert_eq!(castle.tile(0, 18, 7), Some("GATE.3"));
    // the key turns ahead as the player walks, and dropped, it stays
    press(&mut s, 13, 16);
    assert_eq!(thing_at(&s.r.w, "KEY.GOLD"), at("ROOM.GOLD_CASTLE", 22, 9));
    // the chalice travels with the player from the hall into the castle
    press(&mut s, 16, 27);
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_CASTLE", 20, 11));
    assert_eq!(thing_at(&s.r.w, "CHALICE"), at("ROOM.GOLD_CASTLE", 20, 10));
    assert_eq!(s.r.w.s.game.pace, 100);
    // and through the open gate it wins
    press(&mut s, 27, keys.len());
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_INSIDE", 20, 11));
    assert_eq!(thing_at(&s.r.w, "CHALICE"), at("ROOM.GOLD_INSIDE", 20, 10));
    let quest = s.r.w.s.game.components.iter().find(|c| c.name == "QUEST");
    assert_eq!(quest.and_then(|c| c.get("won")), Some(&Value::Bool(true)));
    assert_eq!(s.r.w.s.game.hurry, 0, "the win calms the world");
    // the room's walls glow, and their color cycles the rainbow in a
    // realtime background scene, under the text and the menu too
    assert!(
        s.r.w.s.backgrounds.iter().any(|b| b.realtime),
        "the glow goes on"
    );
    let hall =
        s.r.w
            .s
            .maps
            .iter()
            .find(|m| m.name == "ROOM.GOLD_INSIDE")
            .unwrap();
    assert_eq!(hall.tile(0, 0, 0), Some("WALL.GLOW"));
    assert_eq!(hall.tile(0, 14, 3), Some("WALL.GLOW"));
    assert_eq!(hall.tile(0, 1, 1), Some("FLOOR"));
}

/// The Adventure test's winning playthrough.
#[test]
fn golden_adventure_chalice() {
    golden_of(adventure_step3(), "adventure_chalice", ADVENTURE_CHALICE);
}

/// The Adventure test's playthrough: out of the castle, west through the
/// hall into the corridor and back, and north into the castle again.
#[test]
fn golden_adventure() {
    let keys = format!(
        "{}{}h l {}{}",
        "j ".repeat(7),
        "h ".repeat(19),
        "l ".repeat(14),
        "u ".repeat(5)
    );
    golden_of(adventure_calm(), "adventure", &keys);
}

/// Step 3, a defeat: into the corridor, where the yellow dragon comes; back
/// west over the edge into the hall, where it follows and swallows the
/// player; the scene's choice starts again from the castle.
fn adventure_eaten_keys() -> String {
    format!(
        "j j n n n n {}l {}h {}enter 1",
        "l ".repeat(16),
        ". ".repeat(9),
        ". ".repeat(16)
    )
}

/// Step 3, a dragon slain: the sword taken eastward in the castle and
/// carried into the corridor; the dragon comes toward the player, and the
/// sword carried ahead touches it diagonally. `r` starts again and wakes
/// it.
fn adventure_slay_keys() -> String {
    format!(
        "y h h h b l l n l j n n n n {}l n {}l r",
        "l ".repeat(16),
        "l ".repeat(8)
    )
}

fn thing(w: &World, kind: &str) -> usize {
    (0..w.s.entities.len())
        .find(|&e| w.s.get(e).alive && w.s.get(e).kind == kind)
        .unwrap()
}

fn dragon_field(w: &World, field: &str) -> Value {
    let d = thing(w, "DRAGON.YELLOW");
    w.s.get(d)
        .components
        .iter()
        .find(|c| c.name == "BEAST")
        .and_then(|c| c.get(field))
        .cloned()
        .unwrap()
}

#[test]
fn adventure_a_dragon_hunts_over_the_edge_and_swallows() {
    use rlml_core::rt::play::Session;
    let f = adventure_step3();
    let m = model(&f);
    let mut s = Session::start(&m, 7).unwrap();
    let keys = adventure_eaten_keys();
    let keys: Vec<&str> = keys.split_whitespace().collect();
    let at = |room: &str, x: i32, y: i32| (room.to_string(), x, y);
    let mut i = 0;
    let mut press = |s: &mut Session, n: usize| {
        for k in &keys[i..i + n] {
            s.press(k).unwrap();
        }
        i += n;
    };
    // into the corridor: the dragon hunts
    press(&mut s, 23);
    assert_eq!(room_of(&s.r.w), at("ROOM.CORRIDOR.EAST", 1, 4));
    press(&mut s, 9);
    assert_eq!(dragon_field(&s.r.w, "chasing"), Value::Bool(true));
    // out west: the dragon keeps the cell the player left by
    press(&mut s, 1);
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_HALL", 39, 4));
    assert_eq!(dragon_field(&s.r.w, "has_trail"), Value::Bool(true));
    // it follows over the edge and swallows the player
    press(&mut s, 16);
    let d = thing(&s.r.w, "DRAGON.YELLOW");
    let hero = player(&s.r.w);
    assert_eq!(thing_at(&s.r.w, "DRAGON.YELLOW").0, "ROOM.GOLD_HALL");
    assert!(
        matches!(s.r.w.s.get(hero).place, Place::In { holder, .. } if holder == d),
        "in the dragon's belly"
    );
    assert!(s.r.in_scene());
    // the scene's choice: start again from the castle, with turns again
    press(&mut s, 2);
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_CASTLE", 19, 9));
    // the dragon forgets the hunt and goes home, so it does not wait at
    // the castle's door
    assert_eq!(thing_at(&s.r.w, "DRAGON.YELLOW").0, "ROOM.CORRIDOR.EAST");
    assert_eq!(dragon_field(&s.r.w, "chasing"), Value::Bool(false));
    assert_eq!(dragon_field(&s.r.w, "has_trail"), Value::Bool(false));
    s.press("j").unwrap();
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_CASTLE", 19, 10));
}

#[test]
fn adventure_the_sword_slays_a_dragon_and_reset_wakes_it() {
    use rlml_core::rt::play::Session;
    let f = adventure_step3();
    let m = model(&f);
    let mut s = Session::start(&m, 7).unwrap();
    let keys = adventure_slay_keys();
    let keys: Vec<&str> = keys.split_whitespace().collect();
    let at = |room: &str, x: i32, y: i32| (room.to_string(), x, y);
    let n = keys.len();
    for k in &keys[..n - 2] {
        s.press(k).unwrap();
    }
    // the dragon comes, and the sword is one step from touching it
    assert_eq!(room_of(&s.r.w), at("ROOM.CORRIDOR.EAST", 9, 5));
    assert_eq!(
        thing_at(&s.r.w, "DRAGON.YELLOW"),
        at("ROOM.CORRIDOR.EAST", 12, 4)
    );
    assert_eq!(dragon_field(&s.r.w, "dead"), Value::Bool(false));
    // a step east carries the sword diagonally beside it: the touch slays
    s.press(keys[n - 2]).unwrap();
    assert_eq!(thing_at(&s.r.w, "SWORD"), at("ROOM.CORRIDOR.EAST", 11, 5));
    assert_eq!(dragon_field(&s.r.w, "dead"), Value::Bool(true));
    s.press("r").unwrap();
    assert_eq!(room_of(&s.r.w), at("ROOM.GOLD_CASTLE", 19, 9));
    assert_eq!(dragon_field(&s.r.w, "dead"), Value::Bool(false));
}

#[test]
fn golden_adventure_eaten() {
    golden_of(
        adventure_step3(),
        "adventure_eaten",
        &adventure_eaten_keys(),
    );
}

#[test]
fn golden_adventure_slay() {
    golden_of(adventure_step3(), "adventure_slay", &adventure_slay_keys());
}

/// Step 4: the magnet pulls the loose chalice across the hall, a cell a
/// round, until it lies beside it; the player waits in the castle.
#[test]
fn adventure_the_magnet_pulls_the_chalice() {
    use rlml_core::rt::play::Session;
    let m = model(&adventure_step4());
    let mut s = Session::start(&m, 7).unwrap();
    let (_, x0, y0) = thing_at(&s.r.w, "CHALICE");
    let (_, mx, my) = thing_at(&s.r.w, "MAGNET");
    let gap = |x: i32, y: i32| (x - mx).abs().max((y - my).abs());
    s.press(".").unwrap();
    let (room, x1, y1) = thing_at(&s.r.w, "CHALICE");
    assert_eq!(room, "ROOM.GOLD_HALL");
    assert!(gap(x1, y1) < gap(x0, y0), "a step toward the magnet");
    for _ in 0..19 {
        s.press(".").unwrap();
    }
    let (_, x, y) = thing_at(&s.r.w, "CHALICE");
    assert_eq!(gap(x, y), 1, "beside the magnet, not on it");
    assert_eq!(room_of(&s.r.w).0, "ROOM.GOLD_CASTLE");
}

/// The rooms of every thing but the player, by kind.
fn rooms(w: &World) -> Vec<(String, String)> {
    (0..w.s.entities.len())
        .filter(|&e| w.s.get(e).alive && Some(e) != w.s.player)
        .filter_map(|e| match w.s.get(e).place {
            Place::Map(p) => Some((w.s.get(e).kind.clone(), w.s.maps[p.map].name.clone())),
            _ => None,
        })
        .collect()
}

/// Step 4's goal: the bat moves a thing from one room into another while
/// the player waits in the castle, elsewhere.
#[test]
fn adventure_the_bat_carries_things_where_the_player_is_not() {
    use rlml_core::rt::play::Session;
    let m = model(&adventure_step4());
    let mut s = Session::start(&m, 7).unwrap();
    let mut seen = Vec::new();
    for _ in 0..200 {
        let before = rooms(&s.r.w);
        s.press(".").unwrap();
        let after = rooms(&s.r.w);
        let hero = room_of(&s.r.w).0;
        for ((kind, from), (_, to)) in before.iter().zip(&after) {
            if from != to && kind != "BAT" && *from != hero && *to != hero {
                assert_eq!(after.iter().find(|t| t.0 == "BAT").unwrap().1, *to);
                seen.push((kind.clone(), from.clone(), to.clone()));
            }
        }
    }
    assert_eq!(room_of(&s.r.w).0, "ROOM.GOLD_CASTLE");
    assert!(
        !seen.is_empty(),
        "the bat carried nothing between other rooms"
    );
}

/// Step 5's playthrough: the whole world chosen, out of the castle, west
/// through the hall into the west corridor and down its shaft into the
/// dark catacombs.
fn adventure_world_keys() -> String {
    format!(
        "j j b b b b {}b b {}j j j j j j j j",
        "h ".repeat(15),
        "h ".repeat(16)
    )
}

#[test]
fn golden_adventure_world() {
    golden_choice_of(
        adventure(),
        "adventure_world",
        Some("GAME_2"),
        &adventure_world_keys(),
    );
}

/// Step 4: a slain dragon does not block, and the bat carries it; `r`
/// wakes it out of the bat's claws. The bat comes by a test command.
#[test]
fn adventure_the_bat_carries_a_dead_dragon() {
    use rlml_core::rt::play::Session;
    let mut f = adventure_step3();
    let ui = f.game.get_mut("ui/main.rlml").unwrap();
    *ui = ui.replace("- RESET r\n", "- RESET r\n- CALL_BAT B\n");
    f.game.insert(
        "logic/test_bat.rlml".into(),
        "```roguescript\ncommand CALL_BAT() cost 0:\n    spawn(BAT, at: actor.at + west + west + west)\n```\n".into(),
    );
    let m = model(&f);
    let mut s = Session::start(&m, 7).unwrap();
    let keys = adventure_slay_keys();
    let keys: Vec<&str> = keys.split_whitespace().collect();
    for k in &keys[..keys.len() - 1] {
        s.press(k).unwrap();
    }
    assert_eq!(dragon_field(&s.r.w, "dead"), Value::Bool(true));
    let d = thing(&s.r.w, "DRAGON.YELLOW");
    assert!(!s.r.w.s.get(d).components.iter().any(|c| c.name == "blocks"));
    // the sword dropped, the bat called: it takes the sword or the dragon
    // first and the other one after its rest
    s.press("d").unwrap();
    s.press("B").unwrap();
    let carried_by_bat = |w: &World| {
        let bat = thing(w, "BAT");
        w.s.get(d)
            .components
            .iter()
            .find(|c| c.name == "CARRIED")
            .and_then(|c| c.get("by"))
            .is_some_and(|v| *v == Value::Entity(bat))
    };
    let mut held = false;
    for _ in 0..400 {
        s.press(".").unwrap();
        if carried_by_bat(&s.r.w) {
            held = true;
            break;
        }
    }
    assert!(held, "the bat never took the dead dragon");
    let before = thing_at(&s.r.w, "DRAGON.YELLOW");
    for _ in 0..5 {
        s.press(".").unwrap();
    }
    assert_ne!(thing_at(&s.r.w, "DRAGON.YELLOW"), before, "carried along");
    s.press("r").unwrap();
    assert_eq!(dragon_field(&s.r.w, "dead"), Value::Bool(false));
    assert!(!carried_by_bat(&s.r.w));
    assert!(s.r.w.s.get(d).components.iter().any(|c| c.name == "blocks"));
}

/// A lit room is seen whole with `sight … room true`: the yard behind the
/// gold castle shows from in front of it, out of the line of sight, and
/// without `room` it does not.
#[test]
fn adventure_a_lit_room_is_seen_whole() {
    use rlml_core::rt::play::Session;
    let seen = |f: &MemFiles| {
        let m = model(f);
        let s = Session::start_choice(&m, 7, Some("GAME_1")).unwrap();
        let p = s.r.w.s.player.unwrap();
        let view = s.r.w.field_of_view(p).unwrap();
        (
            view.contains(&(20, 1)),
            view.contains(&(13, 2)),
            view.contains(&(20, 5)),
            view.contains(&(14, 5)),
        )
    };
    // the yard, a gap in the battlements, the wall around the gap, and the
    // castle's solid inside, a building in the room
    assert_eq!(seen(&adventure()), (true, true, true, true));
    let mut f = adventure();
    let g = f.game.get_mut("game.rlml").unwrap();
    *g = g.replace("dark 3 room true", "dark 3");
    assert_eq!(seen(&f), (false, false, false, false));
}

/// A thing on a wall is taken by a step toward it (`STD.BUMP_WALL`): the
/// step does not go into the wall, and the thing stays there in front.
#[test]
fn adventure_a_thing_on_a_wall_is_taken_by_a_step_toward_it() {
    use rlml_core::rt::play::Session;
    let cell = |m: &str, x: i32, y: i32| (m.to_string(), x, y);
    let mut f = adventure();
    let gold = f.game.get_mut("maps/gold.rlml").unwrap();
    *gold = gold
        .replacen(
            "#...........%%%%%%GGGG%%%%%%...........#",
            "#...........%%%%w%GGGG%%%%%%...........#",
            1,
        )
        .replacen("#..............s...@", "#..................@", 1)
        .replacen("- s FLOOR with SWORD\n", "- w WALL.GOLD with SWORD\n", 1);
    let m = model(&f);
    let mut s = Session::start_choice(&m, 7, Some("GAME_1")).unwrap();
    assert_eq!(thing_at(&s.r.w, "SWORD"), cell("ROOM.GOLD_CASTLE", 16, 7));
    for k in ["y", "h", "h", "k"] {
        s.press(k).unwrap();
    }
    assert_eq!(room_of(&s.r.w), cell("ROOM.GOLD_CASTLE", 16, 8));
    let p = s.r.w.s.player.unwrap();
    let sword = (0..s.r.w.s.entities.len())
        .find(|&e| s.r.w.s.get(e).kind == "SWORD")
        .unwrap();
    assert_eq!(
        s.r.w.s.get(p).get("HOLDING").and_then(|h| h.get("item")),
        Some(&rlml_core::rt::value::Value::Entity(sword))
    );
    assert_eq!(thing_at(&s.r.w, "SWORD"), cell("ROOM.GOLD_CASTLE", 16, 7));
    // out of the wall it comes, turned ahead of the player
    s.press("j").unwrap();
    assert_eq!(thing_at(&s.r.w, "SWORD"), cell("ROOM.GOLD_CASTLE", 16, 10));
}

/// Step 5: each option puts the things where its world wants them.
#[test]
fn adventure_options_place_the_things() {
    use rlml_core::rt::play::Session;
    let m = model(&adventure());
    let start = |option: &str| Session::start_choice(&m, 7, Some(option)).unwrap();
    let s = start("GAME_1");
    assert_eq!(thing_at(&s.r.w, "KEY.BLUE").0, "ROOM.MAZE.A");
    assert_eq!(thing_at(&s.r.w, "CHALICE").0, "ROOM.BLUE_INSIDE");
    assert_eq!(s.r.w.s.game.pace, 100);
    // the small world has no bat, as the original's first game
    let bat =
        |w: &World| (0..w.s.entities.len()).any(|e| w.s.get(e).kind == "BAT" && w.s.get(e).alive);
    assert!(!bat(&s.r.w));
    // the difficulty after the game sets the pace (`game.choices`)
    let hard = Session::start_choice(&m, 7, Some("GAME_1 HARD")).unwrap();
    assert_eq!(hard.r.w.s.game.pace, 70);
    let easy = Session::start_choice(&m, 7, Some("GAME_2 EASY")).unwrap();
    assert_eq!(easy.r.w.s.game.pace, 0, "turn by turn");
    assert!(bat(&easy.r.w));
    let s = start("GAME_2");
    assert_eq!(thing_at(&s.r.w, "KEY.BLUE").0, "ROOM.CATACOMB.FAR");
    assert_eq!(
        thing_at(&s.r.w, "CHALICE"),
        ("ROOM.BLACK_INSIDE".into(), 20, 2)
    );
    // option 3: each thing in another open room, the same for the same seed
    let s = start("GAME_3");
    let kinds = [
        "KEY.GOLD",
        "KEY.BLUE",
        "KEY.BLACK",
        "SWORD",
        "CHALICE",
        "BRIDGE",
        "MAGNET",
    ];
    let rooms: Vec<String> = kinds.iter().map(|k| thing_at(&s.r.w, k).0).collect();
    let distinct: std::collections::HashSet<_> = rooms.iter().collect();
    assert_eq!(distinct.len(), kinds.len(), "{rooms:?}");
    for r in &rooms {
        assert!(!r.ends_with("_INSIDE"), "{rooms:?}");
    }
    let again = start("GAME_3");
    let rooms2: Vec<String> = kinds.iter().map(|k| thing_at(&again.r.w, k).0).collect();
    assert_eq!(rooms, rooms2);
}

/// Step 5: the bridge's deck makes the walls under it passable while it
/// lies, and not while it is carried.
#[test]
fn adventure_the_bridge_opens_walls_only_where_it_lies() {
    use adventure_bot::Bot;
    let m = model(&adventure_bot::world());
    let mut b = Bot::start(&m, 7, 2);
    let tile = |b: &Bot, x: i32, y: i32| {
        let w = &b.s.r.w;
        let id =
            w.s.maps
                .iter()
                .position(|m| m.name == "ROOM.MAZE.B")
                .unwrap();
        w.s.maps[id].tile(0, x, y).unwrap().to_string()
    };
    // the deck lies over the maze's wall at (6, 8)
    assert_eq!(tile(&b, 6, 8), "BRIDGEWAY");
    // taken from the east, the bridge is held west of the player: lifted,
    // the wall is back, and the carried deck opens nothing
    assert!(b.take("BRIDGE", &[(-1, 0)]));
    assert_eq!(b.here().1, (5, 9));
    assert_eq!(tile(&b, 6, 8), "WALL");
    assert_eq!(tile(&b, 5, 8), "WALL", "carried, the deck is over (5, 8)");
    // put down, the deck lies one cell west
    b.drop();
    assert_eq!(b.place_of(b.thing("BRIDGE")).1, (4, 9));
    assert_eq!(tile(&b, 5, 8), "BRIDGEWAY");
    assert_eq!(tile(&b, 6, 8), "WALL");
    // and the player walks over it
    b.walk_to((5, 6));
    assert_eq!(b.here().1, (5, 6));
}

/// Step 5's goal: every option can be played through. The player takes
/// the keys to their gates, the bridge over the black castle's wall, and
/// the chalice home.
#[test]
fn adventure_option_1_can_be_won() {
    use adventure_bot::Bot;
    let m = model(&adventure_bot::world());
    let mut b = Bot::start(&m, 7, 1);
    b.open("KEY.GOLD", "ROOM.GOLD_CASTLE");
    b.open("KEY.BLUE", "ROOM.BLUE_CASTLE");
    b.deliver();
}

#[test]
fn adventure_option_2_can_be_won() {
    use adventure_bot::Bot;
    let m = model(&adventure_bot::world());
    let mut b = Bot::start(&m, 7, 2);
    b.open("KEY.GOLD", "ROOM.GOLD_CASTLE");
    b.open("KEY.BLUE", "ROOM.BLUE_CASTLE");
    b.open("KEY.BLACK", "ROOM.BLACK_CASTLE");
    // the bridge held west, its handle west of the deck: put down at
    // (20, 6), the deck runs north over the wall into the pocket
    assert!(b.take("BRIDGE", &[(-1, 0)]));
    b.go("ROOM.BLACK_INSIDE");
    b.walk_to((20, 6));
    b.drop();
    b.deliver();
}

#[test]
fn adventure_option_3_can_be_won() {
    use adventure_bot::Bot;
    let m = model(&adventure_bot::world());
    for seed in [7, 8, 9] {
        let mut b = Bot::start(&m, seed, 3);
        b.open("KEY.GOLD", "ROOM.GOLD_CASTLE");
        b.deliver();
    }
}

#[test]
fn friends_swap_places_when_they_bump() {
    let m = model(&ryhma());
    let mut r = Runner::new(started(&m));
    let robin = kinds(&r.w, "ROBIN")[0];
    r.run(0).unwrap();
    let p = r.w.s.player.unwrap();
    let (px, py) = at(&r.w, p);
    // Robin stands east of the player
    r.w.s.get_mut(robin).place = Place::Map(Pos {
        map: 0,
        x: px + 1,
        y: py,
    });
    assert!(
        r.player(&cmd("STD.MOVE.EAST")).unwrap(),
        "the bump swaps places (STD 5)"
    );
    assert_eq!(
        (at(&r.w, p), at(&r.w, robin)),
        ((px + 1, py), (px, py)),
        "the mover's own cell does not block the friend"
    );
}

#[test]
fn seats_have_their_own_colors() {
    let m = model(&ryhma());
    let mut w = started(&m);
    let heroes = kinds(&w, "HERO");
    let looks: Vec<_> = heroes
        .iter()
        .map(|&e| {
            let (x, y) = at(&w, e);
            w.render_cells(0)[y as usize][x as usize].fg
        })
        .collect();
    assert_eq!(
        looks,
        [Some([0xf0, 0xd0, 0x40]), Some([0x60, 0xa0, 0xff])],
        "`GLYPH.HERO.SEAT1` and `.SEAT2` (M 7.2)"
    );
    let robin = kinds(&w, "ROBIN")[0];
    let (x, y) = at(&w, robin);
    assert_eq!(
        w.render_cells(0)[y as usize][x as usize].fg,
        Some([0x60, 0xc0, 0x60]),
        "no seat row: the tile's own color"
    );
}

#[test]
fn in_the_group_example_a_wall_takes_the_turn() {
    let m = model(&ryhma());
    let mut r = Runner::new(started(&m));
    r.run(0).unwrap();
    let p = r.w.s.player.unwrap();
    let (_, y) = at(&r.w, p);
    // the cave's west wall is at x 0: stand next to it and walk into it
    r.w.s.get_mut(p).place = Place::Map(Pos { map: 0, x: 1, y });
    assert!(r.player(&cmd("WALK.WEST")).unwrap(), "the bump succeeds");
    assert_eq!(at(&r.w, p), (1, y), "no step");
    assert_eq!(r.w.s.wake_of(p).unwrap().at, 120, "it cost the step's 120");
    assert!(
        log_texts(&r.w)
            .iter()
            .any(|t| t.contains("kolauttaa seinään")),
        "{:?}",
        log_texts(&r.w)
    );
}

#[test]
fn seats_have_their_own_names() {
    let m = model(&ryhma());
    let w = started(&m);
    let heroes = kinds(&w, "HERO");
    let robin = kinds(&w, "ROBIN")[0];
    let name = |e: usize| {
        w.text(
            "fi",
            "STD.MESSAGE.COMBAT.DIED",
            &[("VICTIM".into(), Value::Entity(e))],
        )
    };
    assert_eq!(name(heroes[0]), "Aino kuolee.", "`HERO.SEAT1.NAME` (D 10)");
    assert_eq!(name(heroes[1]), "Eero kuolee.");
    assert_eq!(
        name(robin),
        "Robin kuolee.",
        "a child's own name wins over its parent's seat name"
    );
    let rat = kinds(&w, "RAT")[0];
    assert_eq!(name(rat), "rotta kuolee.", "no seat: the kind's name");
}

#[test]
fn players_going_the_same_way_do_not_dance() {
    let m = model(&ryhma());
    let mut r = Runner::new(started(&m));
    let robin = kinds(&r.w, "ROBIN")[0];
    r.w.s.get_mut(robin).place = Place::Map(Pos { map: 0, x: 1, y: 6 });
    let (a, b) = (r.w.s.active(1).unwrap(), r.w.s.active(2).unwrap());
    // seat 1's hero right behind seat 2's on the open row 4
    r.w.s.get_mut(a).place = Place::Map(Pos { map: 0, x: 3, y: 4 });
    r.w.s.get_mut(b).place = Place::Map(Pos { map: 0, x: 4, y: 4 });
    assert!(
        r.w.s.controlled(a) && r.w.s.controlled(b) && !r.w.s.controlled(robin),
        "`controlled` (M 9.3)"
    );
    r.run(0).unwrap();
    assert_eq!(r.awaiting(), Some(1));
    assert!(
        !r.input(1, &cmd("STD.MOVE.EAST")).unwrap(),
        "no swap with a member a person plays (STD 5)"
    );
    assert_eq!((at(&r.w, a), at(&r.w, b)), ((3, 4), (4, 4)), "nobody moved");
    r.run(0).unwrap();
    assert_eq!(
        (r.awaiting(), r.w.s.game.time),
        (Some(1), 0),
        "seat 1 again: no time went by"
    );
    assert!(r.input(1, &cmd("STD.WAIT")).unwrap());
    r.run(0).unwrap();
    assert!(r.input(2, &cmd("STD.MOVE.EAST")).unwrap());
    r.run(0).unwrap();
    assert!(
        r.input(1, &cmd("STD.MOVE.EAST")).unwrap(),
        "the way is free now"
    );
    assert_eq!(
        (at(&r.w, a), at(&r.w, b)),
        ((4, 4), (5, 4)),
        "both went east, one behind the other"
    );
}

#[test]
fn a_follower_still_passes_the_player() {
    let m = model(&ryhma());
    let mut r = Runner::new(started(&m));
    let robin = kinds(&r.w, "ROBIN")[0];
    let a = r.w.s.active(1).unwrap();
    r.w.s.get_mut(a).place = Place::Map(Pos { map: 0, x: 3, y: 4 });
    r.w.s.get_mut(robin).place = Place::Map(Pos { map: 0, x: 2, y: 4 });
    assert!(!r.w.s.controlled(robin), "Robin is played by its ai");
    // Robin bumps into the player: one of them is no person's, so they swap
    let env =
        rlml_core::rt::eval::Env::new(rlml_core::rt::eval::BodyKind::Handler, "test", None, "test");
    let out = r.w.start_command(robin, &cmd("STD.MOVE.EAST")).unwrap();
    let _ = env;
    assert!(
        matches!(out, rlml_core::rt::eval::Outcome::Done { .. }),
        "{out:?}"
    );
    assert_eq!(
        (at(&r.w, robin), at(&r.w, a)),
        ((3, 4), (2, 4)),
        "the follower passes in a corridor (STD 5)"
    );
}

#[test]
fn control_that_will_move_counts_as_controlled() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut c = 0;
    let mut r = seats_game(&m, 1, |w| c = second_member(w));
    let a = r.w.s.active(1).unwrap();
    assert!(!r.w.s.controlled(c), "the other member, played by its rule");
    r.w.s.unschedule(a);
    assert!(
        r.w.s.controlled(c),
        "the controlled member cannot act: control moves to `c` when it wakes (M 6.1.10)"
    );
}

/// Another game's play-through tests, saved and loaded at every 60th key
/// and replayed from their input log: `RLML_GAME=DIR cargo test -p
/// rlml-core --test run_mini other_game -- --ignored` with the keys in
/// `DIR/testit/*.keys`.
#[test]
#[ignore]
fn other_game_saves_and_replays() {
    let Some(dir) = std::env::var_os("RLML_GAME") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut f = files(&[]);
    read_tree(&dir, &dir, &mut f.game);
    let m = model(&f);
    let mut tests: Vec<_> = std::fs::read_dir(dir.join("testit"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "keys"))
        .collect();
    tests.sort();
    for t in tests {
        let text = std::fs::read_to_string(&t).unwrap();
        let keys: Vec<&str> = text.split_whitespace().collect();
        replays_the_same(&m, None, &keys);
        let mut whole = rlml_core::rt::play::Session::start(&m, 7).unwrap();
        for k in &keys {
            whole.press(k).unwrap();
        }
        for cut in (0..keys.len()).step_by(60) {
            let mut s = rlml_core::rt::play::Session::start(&m, 7).unwrap();
            for k in &keys[..cut] {
                s.press(k).unwrap();
            }
            let save = rlml_core::rt::save::Save::read(&s.r.save().write()).unwrap();
            s.r = Runner::load(&m, &save).unwrap();
            s.r.run(0).unwrap();
            for k in &keys[cut..] {
                s.press(k).unwrap();
            }
            assert!(
                s.r.w.s == whole.r.w.s,
                "{}: saved after key {cut}, the game went otherwise",
                t.display()
            );
            assert_eq!(s.r.w.log, whole.r.w.log, "{}: cut {cut}", t.display());
        }
        eprintln!("ok {} ({} keys)", t.display(), keys.len());
    }
}

// ---- exits by a step (STD 5) ----

#[test]
fn a_member_stepping_onto_step_stairs_goes_and_a_rat_does_not() {
    let m = model(&mini());
    let mut w = started(&m);
    let stairs = cells_of(
        &std::fs::read_to_string(repo().join("esimerkit/mini/maps/caves.rlml")).unwrap(),
        "CAVE_A",
        '>',
    )[0];
    // a rat west of the stairs steps onto them: no travel (STD 14: later,
    // with several active maps, also others will use them)
    let rat = kinds(&w, "RAT")[0];
    put(&mut w, rat, (stairs.0 - 1, stairs.1));
    w.start_command(rat, &cmd("STD.MOVE.EAST")).unwrap();
    assert_eq!(at(&w, rat), stairs);
    assert!(
        w.travels.is_empty(),
        "only a seat's member takes `step` stairs"
    );
    // the player in its place steps onto them: travel at the action's end
    let p = player(&w);
    put(&mut w, rat, (1, 1));
    put(&mut w, p, (stairs.0 - 1, stairs.1));
    w.start_command(p, &cmd("STD.MOVE.EAST")).unwrap();
    assert_eq!(w.travels.len(), 1, "EXIT_STEP asked for the travel");
    assert_eq!(w.travels[0].map, "CAVE_B");
    // walk_avoid's query knows the stairs
    let mut env =
        rlml_core::rt::eval::Env::new(rlml_core::rt::eval::BodyKind::Handler, "test", None, "test");
    env.map = Some(0);
    let on = |w: &mut World, env: &mut rlml_core::rt::eval::Env, (x, y): (i32, i32)| {
        w.call_function(
            "STD.EXIT_CELL",
            vec![
                (None, Value::Entity(p)),
                (None, Value::Pos(Pos { map: 0, x, y })),
            ],
            env,
        )
        .unwrap()
    };
    assert_eq!(on(&mut w, &mut env, stairs), Value::Bool(true));
    assert_eq!(on(&mut w, &mut env, (2, 2)), Value::Bool(false));
}

// ---- joining and leaving mid-game (M 8.2, moninpeli vaihe 3) ----

fn one_seat(m: &Model) -> Runner<'_> {
    let mut r = seats_game(m, 1, |_| {});
    assert_eq!(r.run(0).unwrap(), Status::Input);
    r
}

#[test]
fn a_seat_joins_mid_game_and_gets_a_character() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = one_seat(&m);
    assert_eq!(r.w.s.seats.len(), 1);
    assert_eq!(r.join().unwrap(), Some(2), "the lowest free number");
    let hero = r.w.s.active(1).unwrap();
    let new =
        r.w.s
            .active(2)
            .expect("JOIN_PLAYER gave seat 2 a character (STD 7.2)");
    assert!(
        at(&r.w, new).0.abs_diff(at(&r.w, hero).0) <= 2,
        "next to the player"
    );
    assert_eq!(r.join().unwrap(), None, "`seats 1..2`: no third seat");
    assert_eq!(r.run(0).unwrap(), Status::Input);
}

#[test]
fn a_seat_leaves_and_its_members_follow() {
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = one_seat(&m);
    r.join().unwrap();
    r.run(0).unwrap();
    let left = r.w.s.active(2).unwrap();
    assert!(r.leave_seat(2).unwrap());
    assert!(r.w.s.seat(2).is_none(), "the seat is free");
    assert_eq!(r.w.s.seat_of(left), None, "its member lost `seat`");
    assert!(
        r.w.s.get(left).has("ai") && r.w.s.get(left).has("STD.FOLLOW"),
        "PART_PLAYER made it a follower"
    );
    assert!(
        !r.leave_seat(1).unwrap(),
        "`seats 1..2`: the last seat leaves by quitting"
    );
    assert_eq!(r.run(0).unwrap(), Status::Input);
    // the freed number goes to the next to join
    assert_eq!(r.join().unwrap(), Some(2));
}

#[test]
fn joining_and_leaving_replay_and_save() {
    use rlml_core::rt::input::{InputLog, Replay};
    use rlml_core::rt::save::Save;
    let f = files(&[("game.rlml", SEATS)]);
    let m = model(&f);
    let mut r = one_seat(&m);
    let wait = |r: &mut Runner| {
        let n = r.awaiting().unwrap();
        r.input(n, &cmd("STD.WAIT")).unwrap();
        r.run(0).unwrap();
    };
    wait(&mut r);
    r.join().unwrap();
    r.run(0).unwrap();
    for _ in 0..4 {
        wait(&mut r);
    }
    // saved and loaded with two seats, they go on the same
    let save = Save::read(&r.save().write()).unwrap();
    let mut loaded = Runner::load(&m, &save).unwrap();
    loaded.run(0).unwrap();
    assert_eq!(
        loaded.w.s.seats, r.w.s.seats,
        "the seat table goes with the save (M 5.2)"
    );
    r.leave_seat(2).unwrap();
    r.run(0).unwrap();
    wait(&mut r);
    let text = r.input_log().write().unwrap();
    assert!(
        text.contains(" 2 join\n") && text.contains(" 2 leave_seat\n"),
        "{text}"
    );
    let got =
        Replay::run(&m, &InputLog::read(&text).unwrap()).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(
        got.w.s == r.w.s,
        "the replay joins and leaves as the game did (M 4.4)\n{text}"
    );
}

#[test]
fn a_follower_whose_leaders_are_on_another_map_wanders() {
    // both heroes go down to the vault; Robin stays in the cave, whose
    // time goes on as a member's map, and wanders (STD 6, M 6.1.10)
    let m = model(&ryhma());
    let mut r = Runner::new(started(&m));
    let robin = kinds(&r.w, "ROBIN")[0];
    let vault = r.w.load_map("VAULT").unwrap();
    for (i, h) in kinds(&r.w, "HERO").into_iter().enumerate() {
        r.w.s.get_mut(h).place = Place::Map(Pos {
            map: vault,
            x: 2 + i as i32,
            y: 2,
        });
    }
    let start = at(&r.w, robin);
    let mut moved = false;
    for _ in 0..12 {
        assert_eq!(r.run(0).unwrap(), Status::Input);
        let n = r.awaiting().unwrap();
        // Robin is seat 1's member: seat 1 keeps its hero controlled
        assert_ne!(r.w.s.player, Some(robin));
        r.input(n, &cmd("STD.WAIT")).unwrap();
        assert_eq!(r.w.s.at(robin).unwrap().map, 0, "Robin stays in the cave");
        moved |= at(&r.w, robin) != start;
    }
    assert!(moved, "Robin wanders");
}

/// Step 5's player: plays a chosen Adventure through by reading the world
/// as a player would see the map, room by room. The dragons and the bat are
/// left out, so a win shows that the option can be won, not how hard it is.
mod adventure_bot {
    use super::*;
    use rlml_core::rt::play::Session;
    use std::collections::{HashSet, VecDeque};

    type Cell = (i32, i32);
    const DIRS: [Cell; 8] = [
        (0, -1),
        (0, 1),
        (-1, 0),
        (1, 0),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ];

    /// The world without the dragons, the bat and the magnet.
    pub fn world() -> MemFiles {
        let mut f = adventure();
        for (file, from, to) in [
            (
                "maps/gold.rlml",
                "- D FLOOR with DRAGON.YELLOW\n",
                "- D FLOOR\n",
            ),
            ("maps/gold.rlml", "- B FLOOR with BAT\n", "- B FLOOR\n"),
            ("maps/gold.rlml", "- m FLOOR with MAGNET\n", "- m FLOOR\n"),
            (
                "maps/mazes.rlml",
                "- D FLOOR with DRAGON.GREEN\n",
                "- D FLOOR\n",
            ),
            (
                "maps/black.rlml",
                "- D FLOOR with DRAGON.RED\n",
                "- D FLOOR\n",
            ),
        ] {
            let text = f.game.get_mut(file).unwrap();
            assert!(text.contains(from), "{file}: {from}");
            *text = text.replace(from, to);
        }
        f
    }

    fn key(d: Cell) -> &'static str {
        match d {
            (0, -1) => "k",
            (0, 1) => "j",
            (-1, 0) => "h",
            (1, 0) => "l",
            (-1, -1) => "y",
            (1, -1) => "u",
            (-1, 1) => "b",
            (1, 1) => "n",
            _ => unreachable!(),
        }
    }

    fn side_dir(side: &str) -> Cell {
        match side {
            "N" => (0, -1),
            "S" => (0, 1),
            "E" => (1, 0),
            "W" => (-1, 0),
            _ => unreachable!(),
        }
    }

    pub struct Bot<'m> {
        pub s: Session<'m>,
        pub option: i32,
    }

    impl<'m> Bot<'m> {
        pub fn start(m: &'m Model, seed: u64, option: i32) -> Self {
            let choice = format!("GAME_{option}");
            let s = Session::start_choice(m, seed, Some(&choice)).unwrap();
            Bot { s, option }
        }

        fn w(&self) -> &World<'_> {
            &self.s.r.w
        }

        fn press(&mut self, k: &str) {
            self.s.press(k).unwrap();
        }

        /// The player's map and cell.
        pub fn here(&self) -> (usize, Cell) {
            let w = self.w();
            match w.s.get(w.s.player.unwrap()).place {
                Place::Map(p) => (p.map, (p.x, p.y)),
                _ => panic!("the player is off the map"),
            }
        }

        pub fn map_name(&self, m: usize) -> String {
            self.w().s.maps[m].name.clone()
        }

        fn map_id(&self, name: &str) -> usize {
            self.w().s.maps.iter().position(|m| m.name == name).unwrap()
        }

        fn blocked(&self, m: usize, c: Cell) -> bool {
            let map = &self.w().s.maps[m];
            if c.0 < 0 || c.1 < 0 || c.0 >= map.width || c.1 >= map.height {
                return true;
            }
            match map.tile(0, c.0, c.1) {
                Some(t) => t.starts_with("WALL") || ["GATE", "GATE.1", "GATE.2"].contains(&t),
                None => true,
            }
        }

        fn label(&self, m: usize, l: &str) -> Vec<Cell> {
            self.w().s.maps[m].label(l).to_vec()
        }

        fn edges(&self, m: usize) -> HashSet<Cell> {
            ["N", "S", "E", "W"]
                .iter()
                .flat_map(|l| self.label(m, l))
                .collect()
        }

        fn component(&self, e: usize, c: &str, f: &str) -> Option<Value> {
            self.w()
                .s
                .get(e)
                .components
                .iter()
                .find(|x| x.name == c)
                .and_then(|x| x.get(f))
                .cloned()
        }

        fn has(&self, e: usize, c: &str) -> bool {
            self.w().s.get(e).components.iter().any(|x| x.name == c)
        }

        pub fn thing(&self, kind: &str) -> usize {
            let w = self.w();
            (0..w.s.entities.len())
                .find(|&e| w.s.get(e).alive && w.s.get(e).kind == kind)
                .unwrap_or_else(|| panic!("no {kind}"))
        }

        pub fn place_of(&self, e: usize) -> (usize, Cell) {
            match self.w().s.get(e).place {
                Place::Map(p) => (p.map, (p.x, p.y)),
                _ => panic!("{e} is off the map"),
            }
        }

        fn held(&self) -> Option<usize> {
            let hero = self.w().s.player.unwrap();
            match self.component(hero, "HOLDING", "item") {
                Some(Value::Entity(e)) => Some(e),
                _ => None,
            }
        }

        /// Cells with things the player would take by stepping on them.
        fn things_on(&self, m: usize) -> HashSet<Cell> {
            let w = self.w();
            let held = self.held();
            (0..w.s.entities.len())
                .filter(|&e| w.s.get(e).alive && Some(e) != held && self.has(e, "PORTABLE"))
                .filter_map(|e| match w.s.get(e).place {
                    Place::Map(p) if p.map == m => Some((p.x, p.y)),
                    _ => None,
                })
                .collect()
        }

        fn step_ok(&self, m: usize, a: Cell, d: Cell) -> bool {
            let b = (a.0 + d.0, a.1 + d.1);
            if self.blocked(m, b) {
                return false;
            }
            // no corner cutting (M 3.4: corners false)
            !(d.0 != 0
                && d.1 != 0
                && (self.blocked(m, (a.0 + d.0, a.1)) || self.blocked(m, (a.0, a.1 + d.1))))
        }

        /// A way on the player's map to a cell that `goal` accepts, without
        /// stepping on an edge's cell or a thing.
        fn route(&self, goal: &dyn Fn(Cell) -> bool) -> Option<Vec<Cell>> {
            let (m, from) = self.here();
            if goal(from) {
                return Some(vec![from]);
            }
            let mut avoid = self.edges(m);
            avoid.extend(self.things_on(m));
            let mut prev = std::collections::HashMap::new();
            let mut q = VecDeque::from([from]);
            prev.insert(from, from);
            let mut end = None;
            while let Some(a) = q.pop_front() {
                if goal(a) && a != from {
                    end = Some(a);
                    break;
                }
                for d in DIRS {
                    let b = (a.0 + d.0, a.1 + d.1);
                    if prev.contains_key(&b) || avoid.contains(&b) || !self.step_ok(m, a, d) {
                        continue;
                    }
                    prev.insert(b, a);
                    q.push_back(b);
                }
            }
            let mut route = vec![end?];
            while *route.last().unwrap() != from {
                route.push(prev[route.last().unwrap()]);
            }
            route.reverse();
            Some(route)
        }

        /// Walks the way `route` finds.
        fn walk(&mut self, goal: &dyn Fn(Cell) -> bool) {
            let (m, from) = self.here();
            let route = self
                .route(goal)
                .unwrap_or_else(|| panic!("no way on {} from {from:?}", self.map_name(m)));
            for w in route.windows(2) {
                let d = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                self.press(key(d));
                assert_eq!(self.here(), (m, w[1]), "a step went astray");
            }
        }

        /// Steps out over the room's edge `side`.
        fn cross(&mut self, side: &str) {
            let (m, _) = self.here();
            let d = side_dir(side);
            let edge: HashSet<Cell> = self
                .label(m, side)
                .into_iter()
                .filter(|&c| !self.blocked(m, c))
                .collect();
            let edges = self.edges(m);
            let things = self.things_on(m);
            let ok: Vec<Cell> = edge
                .iter()
                .map(|c| (c.0 - d.0, c.1 - d.1))
                .filter(|c| !edges.contains(c) && !self.blocked(m, *c))
                .filter(|c| !things.contains(&(c.0 + d.0, c.1 + d.1)))
                .collect();
            self.walk(&|c| ok.contains(&c));
            self.press(key(d));
            assert_ne!(
                self.here().0,
                m,
                "no crossing {side} from {}",
                self.map_name(m)
            );
        }

        /// The neighbour over `side`, as the game's `EDGE_STEP` picks it.
        fn next(&self, m: usize, side: &str) -> Option<usize> {
            let vars = &self.w().s.maps[m].vars;
            let var = |n: &str| {
                vars.iter()
                    .find(|(k, _)| k == n)
                    .and_then(|(_, v)| match v {
                        Value::Name(n) => Some(n.clone()),
                        _ => None,
                    })
            };
            let small = if self.option == 1 {
                var(&format!("{side}1"))
            } else {
                None
            };
            let to = small.or_else(|| var(side))?;
            let open = self.label(m, side).iter().any(|&c| !self.blocked(m, c));
            open.then(|| self.map_id(&to))
        }

        /// Goes room by room to the map `name`.
        pub fn go(&mut self, name: &str) {
            let target = self.map_id(name);
            let (start, _) = self.here();
            let mut prev = std::collections::HashMap::new();
            prev.insert(start, (start, ""));
            let mut q = VecDeque::from([start]);
            while let Some(m) = q.pop_front() {
                for side in ["N", "S", "E", "W"] {
                    if let Some(n) = self.next(m, side)
                        && !prev.contains_key(&n)
                    {
                        prev.insert(n, (m, side));
                        q.push_back(n);
                    }
                }
            }
            assert!(prev.contains_key(&target), "no way to {name}");
            let mut sides = vec![];
            let mut m = target;
            while m != start {
                let (p, side) = prev[&m];
                sides.push(side);
                m = p;
            }
            for side in sides.into_iter().rev() {
                self.cross(side);
            }
        }

        /// Takes the thing `kind` by stepping onto it in one of `dirs`,
        /// so that it is held in that direction.
        pub fn take(&mut self, kind: &str, dirs: &[Cell]) -> bool {
            let e = self.thing(kind);
            let (m, at) = self.place_of(e);
            let name = self.map_name(m);
            self.go(&name);
            let edges = self.edges(m);
            for &d in dirs {
                let a = (at.0 - d.0, at.1 - d.1);
                if self.blocked(m, a) || edges.contains(&a) || !self.step_ok(m, a, d) {
                    continue;
                }
                if self.things_on(m).contains(&a) || self.route(&|c| c == a).is_none() {
                    continue;
                }
                self.walk(&|c| c == a);
                self.press(key(d));
                assert_eq!(self.held(), Some(e), "{kind} not taken");
                return true;
            }
            false
        }

        pub fn drop(&mut self) {
            self.press("d");
        }

        pub fn walk_to(&mut self, to: Cell) {
            self.walk(&|c| c == to);
        }

        pub fn wait(&mut self, n: usize) {
            for _ in 0..n {
                self.press(".");
            }
        }

        /// Opens the gate of the castle `castle` with its key: from two
        /// cells below the gate a step north turns the held key ahead of the
        /// player into the gate.
        pub fn open(&mut self, key_kind: &str, castle: &str) {
            assert!(self.take(key_kind, &DIRS), "{key_kind} out of reach");
            self.go(castle);
            let (m, _) = self.here();
            let door = self.label(m, "DOOR");
            let edges = self.edges(m);
            let below: Vec<Cell> = door
                .iter()
                .map(|c| (c.0, c.1 + 2))
                .filter(|c| !edges.contains(c) && !self.blocked(m, *c))
                .collect();
            self.walk(&|c| below.contains(&c));
            self.press(key((0, -1)));
            self.wait(3);
            assert!(!self.blocked(m, door[0]), "the gate of {castle} is open");
            self.drop();
        }

        pub fn won(&self) -> bool {
            let quest = self
                .w()
                .s
                .game
                .components
                .iter()
                .find(|c| c.name == "QUEST");
            quest.and_then(|c| c.get("won")) == Some(&Value::Bool(true))
        }

        /// Takes the chalice and carries it home.
        pub fn deliver(&mut self) {
            assert!(self.take("CHALICE", &DIRS), "the chalice out of reach");
            self.go("ROOM.GOLD_INSIDE");
            assert!(self.won(), "the chalice home wins");
        }
    }
}

/// The yellow dragon fears the gold key, as the original's: with the key
/// in its corridor it keeps away from it.
#[test]
fn adventure_the_yellow_dragon_fears_the_gold_key() {
    use rlml_core::rt::play::Session;
    let mut f = adventure_step3();
    let map = f.game.get_mut("maps/gold.rlml").unwrap();
    *map = map
        .replace("- k FLOOR with KEY.GOLD\n", "- k FLOOR\n")
        .replace(
            "W...................D...............B..E",
            "W...................D...K...........B..E",
        )
        .replace(
            "- D FLOOR with DRAGON.YELLOW\n",
            "- D FLOOR with DRAGON.YELLOW\n- K FLOOR with KEY.GOLD\n",
        );
    let m = model(&f);
    let mut s = Session::start(&m, 7).unwrap();
    let gap = |w: &World| {
        let (_, kx, ky) = thing_at(w, "KEY.GOLD");
        let (_, dx, dy) = thing_at(w, "DRAGON.YELLOW");
        (kx - dx).abs().max((ky - dy).abs())
    };
    assert_eq!(gap(&s.r.w), 4);
    for _ in 0..10 {
        s.press(".").unwrap();
    }
    assert!(gap(&s.r.w) >= 8, "it fled: {}", gap(&s.r.w));
}

/// Options 2 and 3: the bat robs the sword at once, as in the original;
/// in option 2 it swoops from the corridor into the castle.
#[test]
fn adventure_the_bat_robs_the_sword_at_the_start() {
    use rlml_core::rt::play::Session;
    let m = model(&adventure());
    let mut s = Session::start_choice(&m, 7, Some("GAME_2")).unwrap();
    let by_bat = |w: &World| {
        let bat = thing(w, "BAT");
        let sword = thing(w, "SWORD");
        w.s.get(sword)
            .components
            .iter()
            .find(|c| c.name == "CARRIED")
            .and_then(|c| c.get("by"))
            .is_some_and(|v| *v == Value::Entity(bat))
    };
    let mut n = 0;
    while !by_bat(&s.r.w) && n < 30 {
        s.press(".").unwrap();
        n += 1;
    }
    assert!(by_bat(&s.r.w), "the bat has the sword");
    assert!(n < 15, "at once: {n} rounds");
}
