//! The game's hurry in the core (M 6.1.2, RLML-ajastimet.md step 2):
//! `hurry(t)` and `calm()` set and end it, `game.hurry` reads it, a save
//! keeps it, and without a `rest` command it is an error at the call and
//! a warning at loading.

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
REST

include lib/std.rlml

settings
- style ascii
- language fi

map HALL

```
#####
#S..#
#####
```

legend:
- # WALL
- . FLOOR
- S FLOOR as START

```roguescript
command LIGHT() cost 0:
    hurry(400ms)
    return true

command CALM_DOWN() cost 0:
    calm()
    return true

query IN_A_HURRY() -> number:
    return game.hurry
```
"#;

fn files(rest: &str) -> MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("REST", rest));
    f
}

fn model(rest: &str) -> (Model, Vec<String>) {
    let (m, r) = rlml_core::check_game(&files(rest), "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    (m, r.warnings().map(|d| d.to_string()).collect())
}

fn start(m: &Model) -> Runner<'_> {
    let mut w = World::new_game(m, 7).unwrap();
    w.begin().unwrap();
    let mut r = Runner::new(w);
    assert_eq!(r.run(0).unwrap(), Status::Input);
    r
}

fn act(r: &mut Runner, name: &str) -> Result<bool, String> {
    assert_eq!(r.run(0).unwrap(), Status::Input);
    let n = r.awaiting().unwrap();
    r.input(
        n,
        &CommandValue {
            name: name.into(),
            args: vec![],
        },
    )
}

#[test]
fn hurry_and_calm_set_the_games_hurry_and_a_save_keeps_it() {
    let (m, warnings) = model("- rest STD.WAIT");
    assert!(
        warnings.iter().all(|w| !w.contains("hurry")),
        "{warnings:#?}"
    );
    let mut r = start(&m);
    assert_eq!(r.w.s.game.hurry, 0);
    assert!(act(&mut r, "LIGHT").unwrap());
    assert_eq!(r.w.s.game.hurry, 400);
    // the save keeps the hurry, and an old save without it reads as calm
    let text = r.save().write();
    let loaded = Runner::load(&m, &Save::read(&text).unwrap()).unwrap();
    assert_eq!(loaded.w.s.game.hurry, 400);
    assert!(act(&mut r, "CALM_DOWN").unwrap());
    assert_eq!(r.w.s.game.hurry, 0);
    let calm = r.save().write();
    assert!(
        Runner::load(&m, &Save::read(&calm).unwrap())
            .unwrap()
            .w
            .s
            .game
            .hurry
            == 0
    );
}

#[test]
fn without_a_rest_command_hurry_is_an_error_and_a_warning() {
    let (m, warnings) = model("");
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("`hurry` runs the `game` block's `rest` command")),
        "{warnings:#?}"
    );
    let mut r = start(&m);
    let e = act(&mut r, "LIGHT").unwrap_err();
    assert!(e.contains("the game has none"), "{e}");
}
