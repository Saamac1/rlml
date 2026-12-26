//! Keys and contexts (D 11.3, M 8).

use std::path::Path;

use rlml_app::input::{Action, Effect, Input, Keys};
use rlml_core::load::MemFiles;
use rlml_core::model::Model;
use rlml_core::rt::value::{CommandValue, Value};
use termplate_core::keys::{Binding, KeyCode, Mods, parse_binding};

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
        "{:?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
    m
}

fn key(s: &str) -> Binding {
    parse_binding(s).unwrap()
}

fn stack(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

/// Every key name in the specification's `keys` blocks reads (D 11.3).
#[test]
fn spec_key_names_read() {
    let mut bad = Vec::new();
    let mut n = 0;
    for doc in ["dataformaatit", "moottori", "vakiokirjasto", "roguescript"] {
        for e in std::fs::read_dir(repo().join(doc)).unwrap().flatten() {
            let src = std::fs::read_to_string(e.path()).unwrap();
            let mut in_keys = false;
            for line in src.lines() {
                if line.starts_with("keys ") {
                    in_keys = true;
                    continue;
                }
                if !line.starts_with("- ") {
                    in_keys = false;
                    continue;
                }
                if !in_keys {
                    continue;
                }
                let mut words: Vec<&str> = line[2..].split_whitespace().collect();
                // a row marker comes before the action (D 4.8)
                if matches!(words.first(), Some(&"new" | &"override" | &"drop")) {
                    words.remove(0);
                }
                let skip = match words.first() {
                    Some(&"open") | Some(&"toggle") | Some(&"focus") => {
                        2 + usize::from(words.get(2) == Some(&"stack"))
                    }
                    _ => 1,
                };
                for k in &words[skip.min(words.len())..] {
                    n += 1;
                    if let Err(err) = parse_binding(k) {
                        bad.push(format!("{}: {k}: {err}", e.path().display()));
                    }
                }
            }
        }
    }
    assert!(n > 30, "{n} key names");
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_minigames_keys() {
    let f = mini();
    let m = model(&f);
    let keys = Keys::from_model(&m);
    assert_eq!(
        keys.base.as_deref(),
        Some("GAME"),
        "`keys GAME` in the game block"
    );
    let game = stack(&["GAME"]);
    let cmd = |s: &str| Some(Action::Command(s.into()));
    assert_eq!(
        keys.lookup(&game, &key("k")).cloned(),
        cmd("STD.MOVE.NORTH")
    );
    assert_eq!(
        keys.lookup(&game, &key("up")).cloned(),
        cmd("STD.MOVE.NORTH")
    );
    assert_eq!(keys.lookup(&game, &key(">")).cloned(), cmd("STD.TAKE_EXIT"));
    assert_eq!(keys.lookup(&game, &key("<")).cloned(), cmd("STD.TAKE_EXIT"));
    assert_eq!(
        keys.lookup(&game, &key("z")).cloned(),
        Some(Action::Engine("pass".into()))
    );
    assert_eq!(
        keys.lookup(&game, &key("esc")).cloned(),
        Some(Action::Open {
            menu: "PAUSE".into(),
            stack: false
        }),
        "ALWAYS"
    );
    assert_eq!(keys.lookup(&game, &key("q")), None);
    assert!(keys.warnings.is_empty(), "{:?}", keys.warnings);
}

#[test]
fn contexts_stack_and_engine_defaults() {
    let f = mini();
    let m = model(&f);
    let keys = Keys::from_model(&m);
    let menu = stack(&["GAME", "MENU"]);
    // MENU is modal: its `k` is the cursor, not the game's move (D 11.3)
    assert_eq!(
        keys.lookup(&menu, &key("k")).cloned(),
        Some(Action::Engine("cursor.north".into()))
    );
    assert_eq!(
        keys.lookup(&menu, &key("enter")).cloned(),
        Some(Action::Engine("confirm".into()))
    );
    assert_eq!(
        keys.lookup(&menu, &key("l")),
        None,
        "a modal context stops keys it does not bind"
    );
    // ALWAYS is heard above everything: `esc` opens (or closes) the pause menu
    assert_eq!(
        keys.lookup(&menu, &key("esc")).cloned(),
        Some(Action::Open {
            menu: "PAUSE".into(),
            stack: false
        })
    );
}

const PASS: &str = r#"game T
- start ROOM
- keys GAME

include lib/std.rlml

settings
- style ascii
- language fi

keys GAME
- SEARCH s
- repeat #
- MOVE.NORTH k num8
- quit shift+q

keys POPUP passthrough
- close backspace

keys MENU
- confirm o

map ROOM

```
#.#
```

legend:
- # WALL
- . FLOOR as START

```roguescript
command SEARCH(n: number count) cost 120:
    return
```
"#;

#[test]
fn passthrough_and_game_rows_over_defaults() {
    let f = files(&[("game.rlml", PASS)]);
    let m = model(&f);
    let keys = Keys::from_model(&m);
    let popup = stack(&["GAME", "POPUP"]);
    assert_eq!(
        keys.lookup(&popup, &key("backspace")).cloned(),
        Some(Action::Engine("close".into()))
    );
    assert_eq!(
        keys.lookup(&popup, &key("k")).cloned(),
        Some(Action::Command("STD.MOVE.NORTH".into())),
        "passthrough lets the game's keys down"
    );
    let menu = stack(&["GAME", "MENU"]);
    assert_eq!(
        keys.lookup(&menu, &key("o")).cloned(),
        Some(Action::Engine("confirm".into()))
    );
    assert_eq!(
        keys.lookup(&menu, &key("enter")),
        None,
        "the game's row for `confirm` replaces the default keys"
    );
    assert_eq!(
        keys.lookup(
            &stack(&["GAME"]),
            &Binding::key(KeyCode::Char('Q'), Mods::default())
        )
        .cloned(),
        Some(Action::Engine("quit".into())),
        "shift+q is the key Q"
    );
}

#[test]
fn the_repeat_count_goes_to_the_count_parameter() {
    let f = files(&[("game.rlml", PASS)]);
    let m = model(&f);
    let mut input = Input::new(&m);
    let st = input.base_stack();
    assert_eq!(
        input.press(&m, &st, key("#")),
        Effect::Counting(String::new())
    );
    assert_eq!(input.press(&m, &st, key("2")), Effect::Counting("2".into()));
    assert_eq!(
        input.press(&m, &st, key("0")),
        Effect::Counting("20".into())
    );
    assert_eq!(
        input.press(&m, &st, key("s")),
        Effect::Command(CommandValue {
            name: "SEARCH".into(),
            args: vec![(Some("n".into()), Value::Number(20))]
        }),
        "`#20s` (D 11.3)"
    );
    assert_eq!(
        input.press(&m, &st, key("s")),
        Effect::Command(CommandValue {
            name: "SEARCH".into(),
            args: vec![]
        }),
        "the count is used once"
    );
}

#[test]
fn numpad_keys_are_digits_in_a_terminal() {
    let f = files(&[("game.rlml", PASS)]);
    let m = model(&f);
    let mut input = Input::new(&m);
    let st = input.base_stack();
    assert_eq!(
        key("num8"),
        key("8"),
        "`numN` is the key `N` in a terminal (D 11.3)"
    );
    let north = Effect::Command(CommandValue {
        name: "STD.MOVE.NORTH".into(),
        args: vec![],
    });
    assert_eq!(
        input.press(&m, &st, key("8")),
        north,
        "`num8` is bound, so `8` moves"
    );
    // while the count is typed, digits write it whatever they are bound to
    input.press(&m, &st, key("#"));
    assert_eq!(input.press(&m, &st, key("8")), Effect::Counting("8".into()));
    assert_eq!(
        input.press(&m, &st, key("s")),
        Effect::Command(CommandValue {
            name: "SEARCH".into(),
            args: vec![(Some("n".into()), Value::Number(8))]
        })
    );
}

fn ryhma() -> MemFiles {
    let mut f = files(&[]);
    let game = repo().join("esimerkit/ryhma");
    read_tree(&game, &game, &mut f.game);
    f
}

fn pad(s: &str) -> rlml_app::input::PadPress {
    rlml_app::input::PadPress::parse(s).unwrap()
}

#[test]
fn keyboard_parts_and_pads() {
    use rlml_app::input::{Device, Press};
    let m = model(&ryhma());
    let keys = Keys::from_model(&m);
    let game = stack(&["GAME"]);
    let cmd = |s: &str| Some(Action::Command(s.into()));
    assert_eq!(keys.keyboard_parts(), [1, 2]);
    assert_eq!(
        (
            keys.part_of(&key("w")),
            keys.part_of(&key("k")),
            keys.part_of(&key("esc"))
        ),
        (2, 1, 1),
        "a key is its section's (D 11.3)"
    );
    let on = |d: Device, p: Press| keys.lookup_on(&game, d, &p).cloned();
    assert_eq!(
        on(Device::Keyboard(2), Press::Key(key("w"))),
        cmd("WALK.NORTH")
    );
    assert_eq!(
        on(Device::Keyboard(2), Press::Key(key("k"))),
        None,
        "part 2 has its own section in GAME"
    );
    assert_eq!(on(Device::Keyboard(1), Press::Key(key("w"))), None);
    // a context without part sections uses part 1's keys on every part
    let menu = stack(&["GAME", "MENU"]);
    assert_eq!(
        keys.lookup_on(&menu, Device::Keyboard(2), &Press::Key(key("up")))
            .cloned(),
        Some(Action::Engine("cursor.north".into()))
    );
    assert_eq!(
        keys.lookup_on(&menu, Device::Keyboard(2), &Press::Key(key("esc")))
            .cloned(),
        Some(Action::Open {
            menu: "PAUSE".into(),
            stack: false
        }),
        "`ALWAYS` from part 2 too"
    );
    // pads: the game's rows, the engine's defaults and chords
    assert_eq!(
        on(Device::Pad(0), Press::Pad(pad("lstick.up"))),
        cmd("WALK.NORTH")
    );
    assert_eq!(on(Device::Pad(0), Press::Pad(pad("rb"))), cmd("STD.SWITCH"));
    assert_eq!(
        keys.lookup_on(&menu, Device::Pad(0), &Press::Pad(pad("south")))
            .cloned(),
        Some(Action::Engine("confirm".into())),
        "the engine's pad default in MENU (M 8)"
    );
    assert_eq!(
        on(Device::Pad(0), Press::Key(key("w"))),
        None,
        "a pad presses no keys"
    );
    assert_eq!(
        pad("rb+lb+start"),
        pad("lb+rb+start"),
        "a chord's held buttons are sorted"
    );
    assert_ne!(
        pad("start+lb"),
        pad("lb+start"),
        "the last button is the one pressed"
    );
    assert!(rlml_app::input::PadPress::parse("lb+jump").is_err());
    assert_eq!(keys.deadzone(&game), 0.4, "`pad GAME deadzone 40%`");
    assert_eq!(keys.deadzone(&stack(&["MENU"])), 0.5, "the default");
}

#[test]
fn pad_events_make_presses() {
    use rlml_app::pad::{PadState, Raw};
    let mut s = PadState::default();
    let b = |name: &str, down| Raw::Button {
        name: name.into(),
        down,
    };
    let ax = |name: &str, value| Raw::Axis {
        name: name.into(),
        value,
    };
    assert_eq!(s.event(&b("south", true), 0.5), Some(pad("south")));
    assert_eq!(s.event(&b("south", false), 0.5), None);
    // a held shoulder makes a chord
    assert_eq!(s.event(&b("lb", true), 0.5), Some(pad("lb")));
    assert_eq!(s.event(&b("start", true), 0.5), Some(pad("lb+start")));
    s.event(&b("start", false), 0.5);
    s.event(&b("lb", false), 0.5);
    // a stick gives its direction once when it crosses the deadzone
    assert_eq!(
        s.event(&ax("lstick.y", 0.3), 0.5),
        None,
        "inside the deadzone"
    );
    assert_eq!(s.event(&ax("lstick.y", 0.8), 0.5), Some(pad("lstick.up")));
    assert_eq!(s.event(&ax("lstick.y", 0.9), 0.5), None, "held: no repeat");
    assert_eq!(
        s.event(&ax("lstick.y", 0.0), 0.5),
        None,
        "back to the middle"
    );
    assert_eq!(
        s.event(&ax("lstick.x", -0.7), 0.5),
        Some(pad("lstick.left"))
    );
    assert_eq!(s.event(&ax("dpad.y", -1.0), 0.5), Some(pad("dpad.down")));
}

#[test]
fn a_stick_shaking_at_the_deadzones_edge_gives_its_direction_once() {
    use rlml_app::pad::{PadState, Raw};
    let mut s = PadState::default();
    let ax = |value| Raw::Axis {
        name: "lstick.x".into(),
        value,
    };
    assert_eq!(s.event(&ax(0.55), 0.5), Some(pad("lstick.right")));
    assert_eq!(s.released(&ax(0.45), 0.5), None, "still out");
    assert_eq!(s.event(&ax(0.45), 0.5), None);
    assert_eq!(s.event(&ax(0.55), 0.5), None, "no second step");
    // under half the deadzone the stick is back
    assert_eq!(s.released(&ax(0.2), 0.5), Some("lstick.right".into()));
    assert_eq!(s.event(&ax(0.2), 0.5), None);
    assert_eq!(s.event(&ax(0.6), 0.5), Some(pad("lstick.right")));
}

mod xinput {
    use rlml_app::pad::{Raw, Xinput};

    fn report(buttons: u16, lt: u8, rt: u8, axes: [i16; 4]) -> Vec<u8> {
        let mut r = vec![0x00, 0x14];
        r.extend(buttons.to_le_bytes());
        r.extend([lt, rt]);
        for a in axes {
            r.extend(a.to_le_bytes());
        }
        r.extend([0; 6]);
        r
    }

    fn button(name: &str, down: bool) -> Raw {
        Raw::Button {
            name: name.into(),
            down,
        }
    }

    #[test]
    fn a_report_gives_the_buttons_that_changed_by_place() {
        let idle = Xinput::default();
        let a_and_up = idle.read(&report(0x1001, 0, 0, [0; 4])).unwrap();
        assert_eq!(
            idle.changes(&a_and_up),
            vec![button("dpad.up", true), button("south", true)]
        );
        let b = a_and_up.read(&report(0x2000, 0, 0, [0; 4])).unwrap();
        assert_eq!(
            a_and_up.changes(&b),
            vec![
                button("dpad.up", false),
                button("south", false),
                button("east", true)
            ]
        );
    }

    #[test]
    fn the_guide_button_is_not_told() {
        let idle = Xinput::default();
        let guide = idle.read(&report(0x0400, 0, 0, [0; 4])).unwrap();
        assert_eq!(idle.changes(&guide), vec![]);
    }

    #[test]
    fn a_trigger_presses_past_a_quarter_and_lets_go_under_an_eighth() {
        let idle = Xinput::default();
        let light = idle.read(&report(0, 50, 0, [0; 4])).unwrap();
        assert_eq!(idle.changes(&light), vec![]);
        let pressed = light.read(&report(0, 64, 0, [0; 4])).unwrap();
        assert_eq!(light.changes(&pressed), vec![button("lt", true)]);
        let resting = pressed.read(&report(0, 40, 0, [0; 4])).unwrap();
        assert_eq!(pressed.changes(&resting), vec![]);
        let off = resting.read(&report(0, 10, 0, [0; 4])).unwrap();
        assert_eq!(resting.changes(&off), vec![button("lt", false)]);
    }

    #[test]
    fn a_stick_moves_from_minus_one_to_one_with_up_positive() {
        let idle = Xinput::default();
        let up_left = idle
            .read(&report(0, 0, 0, [i16::MIN, i16::MAX, 0, 0]))
            .unwrap();
        assert_eq!(
            idle.changes(&up_left),
            vec![
                Raw::Axis {
                    name: "lstick.x".into(),
                    value: -1.0
                },
                Raw::Axis {
                    name: "lstick.y".into(),
                    value: 1.0
                },
            ]
        );
    }

    #[test]
    fn a_report_that_is_not_input_is_passed_over() {
        let idle = Xinput::default();
        // the LED report the pad sends when it connects
        assert_eq!(idle.read(&[0x01, 0x03, 0x0e]), None);
    }
}
