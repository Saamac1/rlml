//! STD.TIMER (STD 3, RLML-ajastimet.md step 1): a timer counting rounds
//! fires TIMER_DONE once or `every` rounds, stands on a frozen map, and
//! the engine's old `timer` row is a load error that tells where to go.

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

/// A keg that goes off after 3 rounds, a bell every 2 rounds, and a keg
/// in a cellar no one is in.
const GAME: &str = r#"game T
- start HALL
- BOOMS

include lib/std.rlml

settings
- style ascii
- language fi

component BOOMS
- keg number
- bell number
- cellar number

entity KEG
- STD.TIMER left 3

entity BELL
- STD.TIMER left 2 every 2

entity CELLAR_KEG
- STD.TIMER left 3

entity PEBBLE

map HALL

```
#######
#S.KB.#
#######
```

legend:
- # WALL
- . FLOOR
- S FLOOR as START
- K FLOOR with KEG
- B FLOOR with BELL

map CELLAR

```
#####
#AC.#
#####
```

legend:
- # WALL
- . FLOOR
- A FLOOR as C_IN
- C FLOOR with CELLAR_KEG

```roguescript
after begin() as LOAD_CELLAR:
    spawn(PEBBLE, map: CELLAR, at: C_IN)

on STD.TIMER_DONE(e) as COUNT_KEG when e is KEG:
    game.BOOMS.keg += 1

on STD.TIMER_DONE(e) as COUNT_BELL when e is BELL:
    game.BOOMS.bell += 1

on STD.TIMER_DONE(e) as COUNT_CELLAR when e is CELLAR_KEG:
    game.BOOMS.cellar += 1
```
"#;

fn files(game: &str) -> MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), game.into());
    f
}

fn model() -> Model {
    let (m, r) = rlml_core::check_game(&files(GAME), "game.rlml");
    assert!(
        !r.has_errors(),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
    m
}

fn booms(r: &Runner, field: &str) -> i64 {
    r.w.s
        .game
        .components
        .iter()
        .find(|c| c.name == "BOOMS")
        .and_then(|c| c.get(field))
        .and_then(|v| v.as_number())
        .unwrap()
}

/// The player waits `rounds` rounds.
fn wait(r: &mut Runner, rounds: usize) {
    for _ in 0..rounds {
        assert_eq!(r.run(0).unwrap(), Status::Input);
        let n = r.awaiting().unwrap();
        r.input(
            n,
            &CommandValue {
                name: "STD.WAIT".into(),
                args: vec![],
            },
        )
        .unwrap();
    }
    r.run(0).unwrap();
}

fn kind(r: &Runner, k: &str) -> usize {
    (0..r.w.s.entities.len())
        .find(|&e| r.w.s.get(e).kind == k)
        .unwrap()
}

#[test]
fn a_timer_counts_rounds_once_or_every() {
    let m = model();
    let mut w = World::new_game(&m, 7).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    wait(&mut r, 2);
    assert_eq!(booms(&r, "keg"), 0, "not yet");
    assert_eq!(booms(&r, "bell"), 1, "the bell at round 2");
    wait(&mut r, 1);
    assert_eq!(booms(&r, "keg"), 1, "the keg at round 3");
    let keg = kind(&r, "KEG");
    assert!(
        r.w.s.get(keg).get("STD.TIMER").is_none(),
        "a one-off timer goes"
    );
    wait(&mut r, 3);
    assert_eq!(booms(&r, "keg"), 1, "once");
    assert_eq!(booms(&r, "bell"), 3, "every 2 rounds");
    let bell = kind(&r, "BELL");
    assert!(
        r.w.s.get(bell).get("STD.TIMER").is_some(),
        "`every` keeps it"
    );
    // the cellar is frozen: its keg's timer stands (M 6.1.8)
    assert_eq!(booms(&r, "cellar"), 0);
    let cellar = kind(&r, "CELLAR_KEG");
    let left =
        r.w.s
            .get(cellar)
            .get("STD.TIMER")
            .and_then(|c| c.get("left"))
            .and_then(|v| v.as_number());
    assert_eq!(left, Some(3));
}

#[test]
fn the_engines_old_timer_row_is_a_load_error() {
    let game = GAME.replace("entity KEG\n- STD.TIMER left 3", "entity KEG\n- timer");
    let (_, r) = rlml_core::check_game(&files(&game), "game.rlml");
    assert!(
        r.errors().any(|d| d
            .to_string()
            .contains("a timer counting rounds is `STD.TIMER left N`")),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}
