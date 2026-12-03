//! `rlml mapeditor --editor …` with a script as the text editor
//! (RLML-kartografi.md K11, step 8a): a changed cell changes one line, a
//! broken map is discarded without a terminal, an unchanged map writes
//! nothing, and kartografi is not here yet.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const GAME: &str = "game T
- start HALL

include lib/std.rlml

settings
- style ascii
- language fi

> The hall.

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

> After the map.
";

fn game(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rlml-mapeditor-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("game.rlml"), GAME).unwrap();
    dir
}

/// A shell script as the editor: it gets the file as `$1`.
fn script(dir: &Path, body: &str) -> String {
    let p = dir.join("edit.sh");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    format!("sh {}", p.display())
}

fn rlml(dir: &Path, args: &[&str], env_editor: Option<&str>) -> (bool, String, String) {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut c = Command::new(env!("CARGO_BIN_EXE_rlml"));
    c.arg("mapeditor")
        .arg(dir)
        .args(args)
        .arg("--lib")
        .arg(&lib)
        .stdin(Stdio::null())
        .env_remove("RLML_MAPEDITOR")
        .env_remove("VISUAL")
        .env_remove("EDITOR");
    if let Some(e) = env_editor {
        c.env("RLML_MAPEDITOR", e);
    }
    let out = c.output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

#[test]
fn a_changed_cell_changes_one_line() {
    let dir = game("cell");
    let editor = script(&dir, "sed -i.bak 's/#S..#/#S.##/' \"$1\"");
    let (ok, out, err) = rlml(&dir, &["HALL", "--editor", &editor], None);
    assert!(ok, "{out}{err}");
    assert!(out.contains("game.rlml: wrote map HALL"), "{out}");
    let now = std::fs::read_to_string(dir.join("game.rlml")).unwrap();
    let diff: Vec<(&str, &str)> = GAME
        .lines()
        .zip(now.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(diff, vec![("#S..#", "#S.##")]);
    assert_eq!(GAME.lines().count(), now.lines().count());
}

#[test]
fn a_broken_map_is_discarded_without_a_terminal() {
    let dir = game("broken");
    // a cell the legend does not know is a load error
    let editor = script(&dir, "sed -i.bak 's/#S..#/#S.?#/' \"$1\"");
    let (ok, _, err) = rlml(&dir, &["HALL"], Some(&editor));
    assert!(!ok);
    assert!(err.contains("nothing was written"), "{err}");
    assert!(err.contains("the edited map is kept in"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.join("game.rlml")).unwrap(),
        GAME
    );
}

#[test]
fn an_unchanged_map_writes_nothing() {
    let dir = game("same");
    let editor = script(&dir, "true");
    let (ok, out, err) = rlml(&dir, &["HALL", "--editor", &editor], None);
    assert!(ok, "{err}");
    assert!(out.contains("HALL: no change"), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.join("game.rlml")).unwrap(),
        GAME
    );
}

#[test]
fn the_block_keeps_its_name() {
    let dir = game("rename");
    let editor = script(&dir, "sed -i.bak 's/map HALL/map BARN/' \"$1\"");
    let (ok, _, err) = rlml(&dir, &["HALL", "--editor", &editor], None);
    assert!(!ok);
    assert!(err.contains("must stay `map HALL`"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.join("game.rlml")).unwrap(),
        GAME
    );
}

#[test]
fn kartografi_is_the_default_and_comes_later() {
    let dir = game("default");
    let (ok, _, err) = rlml(&dir, &["HALL"], None);
    assert!(!ok);
    assert!(
        err.contains("the editor `kartografi` is not here yet"),
        "{err}"
    );
    assert!(err.contains("--editor text"), "{err}");
}

#[test]
fn an_unknown_map_lists_the_maps() {
    let dir = game("unknown");
    let editor = script(&dir, "true");
    let (ok, _, err) = rlml(&dir, &["CELLAR", "--editor", &editor], None);
    assert!(!ok);
    assert!(err.contains("the game has no map `CELLAR`"), "{err}");
    assert!(err.contains("  HALL"), "{err}");
}
