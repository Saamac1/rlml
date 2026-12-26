//! A write through a `game` component's entity field
//! (`game.HOLDER.who.MARK.n = 5`) writes the entity it leads to, not a
//! field of the `game` component (RS 5.3).

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::rt::play::Session;
use rlml_core::rt::value::Value;

fn read_tree(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        // sound files are not text
        if p.extension().is_some_and(|x| x == "mid") {
            continue;
        }
        // Finder's .DS_Store and other hidden files are no game files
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
- HOLDER

include lib/std.rlml

settings
- style ascii
- language fi

component HOLDER
- who entity default none

component MARK
- n number default 0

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
on begin() as MARK_THE_PLAYER:
    game.HOLDER.who = player
    add(player, MARK())
    game.HOLDER.who.MARK.n = 5
```
"#;

#[test]
fn a_write_through_a_game_fields_entity_writes_the_entity() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), GAME.into());
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let s = Session::start(&m, 7).unwrap();
    let p = s.r.w.s.player.unwrap();
    let mark = s.r.w.s.get(p).components.iter().find(|c| c.name == "MARK");
    assert_eq!(mark.and_then(|c| c.get("n")), Some(&Value::Number(5)));
    let holder = s.r.w.s.game.components.iter().find(|c| c.name == "HOLDER");
    assert_eq!(holder.and_then(|c| c.get("n")), None, "not on `game`");
}
