//! The `title` menu's choice (`game.choice`, D 3.3): `begin` reads the
//! item that started the game, a save and the input log keep it, and a
//! comparison with a name the menu does not have is an error.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::input::{InputLog, Replay};
use rlml_core::rt::play::Session;
use rlml_core::rt::run::Runner;
use rlml_core::rt::save::Save;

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
- title TITLE
- MODE

include lib/std.rlml

settings
- style ascii
- language fi

menu TITLE final
- EASY new_game
- HARD new_game
- EXIT

component MODE
- hard bool default false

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
on begin() as SET_MODE:
    game.MODE.hard = CHOICE
```
"#;

fn files(choice: &str) -> MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("CHOICE", choice));
    f
}

fn model(choice: &str) -> Model {
    let (m, r) = rlml_core::check_game(&files(choice), "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    m
}

fn hard(s: &Session) -> bool {
    let mode = s.r.w.s.game.components.iter().find(|c| c.name == "MODE");
    mode.and_then(|c| c.get("hard")) == Some(&rlml_core::rt::value::Value::Bool(true))
}

#[test]
fn begin_reads_the_choice_and_a_save_and_the_log_keep_it() {
    let m = model("game.choice == HARD");
    let s = Session::start_choice(&m, 7, Some("HARD")).unwrap();
    assert!(hard(&s));
    assert!(!hard(&Session::start_choice(&m, 7, Some("EASY")).unwrap()));
    // without a menu (a session, a test) there is no choice
    let none = Session::start(&m, 7).unwrap();
    assert!(!hard(&none));
    assert_eq!(none.r.w.s.game.choice, None);
    // a save keeps the choice, and an old save without it reads as none
    let text = s.r.save().write();
    let loaded = Runner::load(&m, &Save::read(&text).unwrap()).unwrap();
    assert_eq!(loaded.w.s.game.choice.as_deref(), Some("HARD"));
    let old = none.r.save().write();
    let loaded = Runner::load(&m, &Save::read(&old).unwrap()).unwrap();
    assert_eq!(loaded.w.s.game.choice, None);
    // the input log keeps it, and a replay starts with it
    let log = s.r.input_log();
    let text = log.write().unwrap();
    assert!(text.contains("\nchoice HARD\n"), "{text}");
    let read = InputLog::read(&text).unwrap();
    assert_eq!(read, log);
    let r = Replay::run(&m, &read).unwrap();
    assert!(r.w.s == s.r.w.s);
}

#[test]
fn a_name_the_title_menu_does_not_have_is_an_error() {
    let (_, r) = rlml_core::check_game(&files("game.choice == MEDIUM"), "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`MEDIUM` is not an item of the game's `title` menu")),
        "{errors:#?}"
    );
}
