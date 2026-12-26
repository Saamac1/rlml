//! The game's pace in the core (M 6.1.2, RLML-tahti.md step 1): `pace`
//! starts at the `game` block's value, `pace(t)` changes it at the
//! action's end, `game.pace` reads it, a save keeps it, the seats of a
//! moment take turns round by round, and the loading checks.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::run::{Runner, Status};
use rlml_core::rt::save::Save;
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
- start HALL
- seats 1..2
FIELDS

include lib/std.rlml

settings
- style ascii
- language fi

map HALL

```
######
#AB..#
######
```

legend:
- # WALL
- . FLOOR
- A FLOOR as START
- B FLOOR as P2

```roguescript
override on begin() as STD.SPAWN_PLAYER:
    control(spawn(STD.DEFAULT.PLAYER, at: label(START)), seat: 1)
    control(spawn(STD.DEFAULT.PLAYER, at: label(P2)), seat: 2)

command FASTER() cost 0:
    pace(50ms)
    if game.pace != 100:
        return false
    return true

command TURN_BASED() cost 0:
    pace(none)
    return true
```
"#;

fn files(fields: &str, rest: &str) -> MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = GAME.replace("FIELDS", fields);
    f.game.insert("game.rlml".into(), format!("{game}{rest}"));
    f
}

fn check(fields: &str, rest: &str) -> (Model, Vec<String>, Vec<String>) {
    let (m, r) = rlml_core::check_game(&files(fields, rest), "game.rlml");
    let errors = r.errors().map(|d| d.to_string()).collect();
    let warnings = r.warnings().map(|d| d.to_string()).collect();
    (m, errors, warnings)
}

fn model(fields: &str) -> Model {
    let (m, errors, _) = check(fields, "");
    assert!(errors.is_empty(), "{errors:#?}");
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

/// The seats that get the input, `n` turns in a row, each resting.
fn order(r: &mut Runner, n: usize) -> Vec<u8> {
    let mut out = vec![];
    for _ in 0..n {
        assert_eq!(r.run(0).unwrap(), Status::Input);
        let s = r.awaiting().unwrap();
        out.push(s);
        r.input(s, &cmd("STD.WAIT")).unwrap();
    }
    out
}

#[test]
fn the_pace_starts_from_the_game_changes_at_the_actions_end_and_a_save_keeps_it() {
    let m = model("- pace 100ms\n- rest STD.WAIT");
    let mut r = start(&m);
    assert_eq!(r.w.s.game.pace, 100);
    // `game.pace` still reads the old pace in the action that calls `pace`
    let n = r.awaiting().unwrap();
    assert!(r.input(n, &cmd("FASTER")).unwrap());
    assert_eq!(r.w.s.game.pace, 50);
    let text = r.save().write();
    let loaded = Runner::load(&m, &Save::read(&text).unwrap()).unwrap();
    assert_eq!(loaded.w.s.game.pace, 50);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    let n = r.awaiting().unwrap();
    assert!(r.input(n, &cmd("TURN_BASED")).unwrap());
    assert_eq!(r.w.s.game.pace, 0);
    // a game without a pace writes no pace: an older save reads the same
    let calm = start(&model("- rest STD.WAIT")).save().write();
    let loaded = Runner::load(&m, &Save::read(&calm).unwrap()).unwrap();
    assert_eq!(loaded.w.s.game.pace, 0);
}

#[test]
fn at_a_pace_the_seats_of_a_moment_take_turns_round_by_round() {
    // without a pace the order is the sequence order: seat 1 always first
    let calm = order(&mut start(&model("- rest STD.WAIT")), 6);
    assert_eq!(calm, [1, 2, 1, 2, 1, 2]);
    // at a pace round k starts with seat place k mod 2
    let paced = order(&mut start(&model("- pace 100ms\n- rest STD.WAIT")), 6);
    assert_eq!(paced, [1, 2, 2, 1, 1, 2]);
}

#[test]
fn the_loading_checks_the_pace() {
    let (_, errors, _) = check("- pace 100ms", "");
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`pace` runs the `game` block's `rest` command")),
        "{errors:#?}"
    );
    for bad in [
        "- pace 0ms\n- rest STD.WAIT",
        "- pace fast\n- rest STD.WAIT",
    ] {
        let (_, errors, _) = check(bad, "");
        assert!(
            errors
                .iter()
                .any(|e| e.contains("`pace` takes a time above 0")),
            "{bad}: {errors:#?}"
        );
    }
    // a `pace()` call without `rest` is a warning at loading
    let (_, errors, warnings) = check("", "");
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("`pace` runs the `game` block's `rest` command")),
        "{errors:#?} {warnings:#?}"
    );
}

#[test]
fn the_loading_checks_latch_stop_repeat_and_asking_bindings() {
    let keys = "\nkeys GAME\n- STD.MOVE.EAST l latch\n- stop x\n- repeat r\n- LOOK_AT q\n- pass z latch\n\n```roguescript\ncommand LOOK_AT(d: dir ask) cost 0:\n    return true\n```\n";
    let (_, errors, warnings) = check("- keys GAME\n- pace 100ms\n- rest STD.WAIT", keys);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`latch` makes a command continuous, and `pass` is no command")),
        "{errors:#?}"
    );
    assert_eq!(errors.len(), 1, "{errors:#?}");
    for says in [
        "`repeat` is not in use at a pace",
        "`LOOK_AT` asks for a parameter",
    ] {
        assert!(
            warnings.iter().any(|w| w.contains(says)),
            "{says}: {warnings:#?}"
        );
    }
    // without a pace `latch` and `stop` do nothing
    let keys = "\nkeys GAME\n- STD.MOVE.EAST l latch\n- stop x\n";
    let mut f = files("- keys GAME", keys);
    let g = f.game.get_mut("game.rlml").unwrap();
    *g = g
        .replace("    pace(50ms)\n", "")
        .replace("    pace(none)\n", "");
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    let warnings: Vec<String> = r.warnings().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    for says in [
        "`latch` on `STD.MOVE.EAST` in a game without a pace",
        "`stop` in a game without a pace",
    ] {
        assert!(
            warnings.iter().any(|w| w.contains(says)),
            "{says}: {warnings:#?}"
        );
    }
}
