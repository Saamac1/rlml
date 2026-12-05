//! `rlml gen` (RLML-generointi.md step 6): a generated map alone in the
//! game's ASCII style with its attempts, `--set`, `--show` and
//! `--samples`.

use std::path::{Path, PathBuf};
use std::process::Command;

const GAME: &str = r#"game GENDEMO
- start HOME

include lib/std.rlml

settings
- style ascii
- language fi

tiles
- WALL blocks move sight sound
- STAIR.up
- default blocks none lit

tiles.glyphs ascii
- WALL #
- FLOOR .
- STAIR.up <

entity WALKER

map HOME

```
###
#A#
###
```

legend:
- # WALL
- A FLOOR as START

```roguescript
map LEVEL generate CAVE(fill: 45%)

generator CAVE(fill: percent = 45%) size 30x12 attempts 20:
    carve(tiles(), WALL)
    scatter_tiles(FLOOR, fill)
    repeat 4:
        smooth(floor: FLOOR, wall: WALL)
    connect(floor: FLOOR)
    floor = at(FLOOR)
    entry = floor.choose()
    tile(entry, STAIR.up, label: START)
    far = at(FLOOR) - near(entry, 8)
    require far.count > 0
    require STD.TILE_SHARE(at(FLOOR), min: 35%, max: 60%)
    prefer STD.PATH_LENGTH(label(START), far)
    map.FLOOR = floor
```
"#;

fn game(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rlml-gen-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("game.rlml"), GAME).unwrap();
    dir
}

fn rlml(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new(env!("CARGO_BIN_EXE_rlml"))
        .arg("gen")
        .arg(dir)
        .args(args)
        .arg("--lib")
        .arg(&lib)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn gen_prints_the_map_its_attempts_and_a_local() {
    let dir = game("one");
    let (ok, out, err) = rlml(&dir, &["LEVEL", "--seed", "7", "--show", "floor"]);
    assert!(ok, "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(
        lines[0].starts_with("LEVEL: generator CAVE, seed 7, attempt "),
        "{out}"
    );
    assert!(out.contains('<') && out.contains('#'), "{out}");
    let at = lines.iter().position(|l| *l == "floor:").unwrap();
    assert_eq!(lines[at + 1].len(), 30);
    assert!(
        lines[at + 1..]
            .iter()
            .all(|l| l.chars().all(|c| c == '#' || c == '.'))
    );
    // the same seed, the same map; a map variable shows too
    let (_, again, _) = rlml(&dir, &["LEVEL", "--seed", "7", "--show", "FLOOR"]);
    assert_eq!(again.lines().take(13).collect::<Vec<_>>(), lines[..13]);
}

#[test]
fn gen_samples_count_the_rejections() {
    let dir = game("samples");
    let (ok, out, err) = rlml(&dir, &["LEVEL", "--samples", "20", "--set", "fill=30%"]);
    assert!(ok, "{err}");
    assert!(
        out.starts_with("LEVEL: generator CAVE, 20 samples from seed 1"),
        "{out}"
    );
    assert!(out.contains("rejected at line "), "{out}");
    assert!(out.contains("chosen: "), "{out}");
    let (ok, _, err) = rlml(&dir, &["LEVEL", "--set", "wet=1"]);
    assert!(!ok && err.contains("has no parameter `wet`"), "{err}");
}
