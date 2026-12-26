//! The browser version's Rust side, natively: keys, cells, the bundle
//! and the worker's loop on the STD minigame.

use std::path::Path;
use std::time::Duration;

use rlml_app::events::Event;
use rlml_web::cells::{self, BOLD, CHAR, UNDERLINE, WIDE};
use rlml_web::game::Game;
use rlml_web::keys::binding;
use termplate_core::frame::{Frame, Role};
use termplate_core::keys::parse_binding;
use termplate_core::style::{Attrs, Color, Style, StyleSheet};

fn name(key: &str, code: &str, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    binding(key, code, ctrl, alt, shift).map(|b| b.name())
}

#[test]
fn browser_keys_have_the_terminals_names() {
    let plain = |k: &str, code: &str| name(k, code, false, false, false);
    assert_eq!(plain("h", "KeyH").as_deref(), Some("h"));
    assert_eq!(plain(".", "Period").as_deref(), Some("."));
    assert_eq!(plain("ArrowUp", "ArrowUp").as_deref(), Some("up"));
    assert_eq!(plain("Escape", "Escape").as_deref(), Some("esc"));
    assert_eq!(plain("Enter", "Enter").as_deref(), Some("enter"));
    assert_eq!(plain(" ", "Space").as_deref(), Some("space"));
    assert_eq!(plain("+", "Minus").as_deref(), Some("plus"));
    assert_eq!(plain("-", "Slash").as_deref(), Some("minus"));
    assert_eq!(plain("F5", "F5").as_deref(), Some("f5"));
    assert_eq!(plain("ä", "Quote").as_deref(), Some("ä"));
    // the numpad's digits are digits, as `num8` reads
    assert_eq!(
        plain("8", "Numpad8"),
        Some(parse_binding("num8").unwrap().name())
    );
    // shift makes the character, and shift+tab is its own key
    assert_eq!(name("K", "KeyK", false, false, true).as_deref(), Some("K"));
    assert_eq!(name("?", "Slash", false, false, true).as_deref(), Some("?"));
    assert_eq!(
        name("Tab", "Tab", false, false, true).as_deref(),
        Some("shift+tab")
    );
    // ctrl and alt name the key's place when the layout gives another character
    assert_eq!(
        name("c", "KeyC", true, false, false).as_deref(),
        Some("ctrl+c")
    );
    assert_eq!(
        name("˙", "KeyH", false, true, false).as_deref(),
        Some("alt+h")
    );
    // keys the terminal has no name for
    for k in ["Shift", "Control", "Dead", "Unidentified", "CapsLock"] {
        assert_eq!(plain(k, ""), None, "{k}");
    }
    // a name reads back as the same binding
    for k in [
        ("K", "KeyK", false, false, true),
        ("Tab", "Tab", false, false, true),
        (" ", "Space", false, false, false),
        ("q", "KeyQ", true, false, false),
    ] {
        let b = binding(k.0, k.1, k.2, k.3, k.4).unwrap();
        assert_eq!(parse_binding(&b.name()).unwrap(), b);
    }
}

fn cells_of(buf: &[u32]) -> Vec<[u32; 4]> {
    buf[3..]
        .chunks(4)
        .map(|c| [c[0], c[1], c[2], c[3]])
        .collect()
}

#[test]
fn frames_go_as_changed_cells_with_resolved_looks() {
    let sheet = StyleSheet::default();
    let mut a = Frame::new(4, 2);
    a.put(0, 0, '@', Role::Normal);
    let full = cells::encode(&sheet, None, &a);
    assert_eq!(&full[..3], &[4, 2, 1], "width, height, every cell");
    assert_eq!(cells_of(&full).len(), 8);
    assert_eq!(cells_of(&full)[0], [0, '@' as u32, cells::FG, cells::BG]);

    let mut b = a.clone();
    b.put(1, 1, '#', Role::Selected);
    b.cells[6].style = Some(Style {
        fg: Some(Color::Rgb(1, 2, 3)),
        attrs: Attrs {
            bold: true,
            underline: true,
            ..Attrs::default()
        },
        ..Style::default()
    });
    let diff = cells_of(&cells::encode(&sheet, Some(&a), &b));
    assert_eq!(diff.len(), 2, "{diff:?}");
    // Selected is reverse video: the window's colors swapped
    assert_eq!(diff[0], [5, '#' as u32, cells::BG, cells::FG]);
    assert_eq!(diff[1][1] & CHAR, ' ' as u32);
    assert_eq!(diff[1][1] & (BOLD | UNDERLINE), BOLD | UNDERLINE);
    assert_eq!(diff[1][2], 0x010203);

    // a wide character covers two cells and goes as one
    let mut c = b.clone();
    c.text(0, 1, 4, "界", Role::Normal);
    let diff = cells_of(&cells::encode(&sheet, Some(&b), &c));
    assert_eq!(
        diff.iter().map(|d| d[0]).collect::<Vec<_>>(),
        vec![4],
        "{diff:?}"
    );
    assert_eq!(diff[0][1] & CHAR, '界' as u32);
    assert_ne!(diff[0][1] & WIDE, 0);

    // a new size sends every cell again
    assert_eq!(cells::encode(&sheet, Some(&c), &Frame::new(3, 3))[2], 1);
}

#[test]
fn the_256_color_palette() {
    assert_eq!(cells::ansi(16), 0x000000);
    assert_eq!(cells::ansi(196), 0xff0000);
    assert_eq!(cells::ansi(244), 0x808080);
    assert_eq!(cells::rgb(Color::Reset), None);
    assert_eq!(cells::rgb(Color::White), Some(0xffffff));
}

fn read_tree(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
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
        } else if p.extension().is_some_and(|e| e != "kar") {
            out.push((
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                std::fs::read_to_string(&p).unwrap(),
            ));
        }
    }
}

fn mini() -> rlml_core::load::MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (mut g, mut e) = (vec![], vec![]);
    read_tree(
        &repo.join("esimerkit/mini"),
        &repo.join("esimerkit/mini"),
        &mut g,
    );
    read_tree(&repo, &repo.join("lib"), &mut e);
    rlml_web::bundle::files(g, e)
}

#[test]
fn load_errors_come_as_lines() {
    let mut f = mini();
    f.game
        .insert("game.rlml".into(), "game G\n- start NOWHERE\n".into());
    let e = rlml_web::bundle::load(&f, "game.rlml").unwrap_err();
    assert!(e.contains("game.rlml"), "{e}");
    assert!(rlml_web::bundle::load(&f, "missing.rlml").is_err());
}

#[test]
fn the_workers_loop_plays_the_game() {
    let m = Box::leak(Box::new(
        rlml_web::bundle::load(&mini(), "game.rlml").unwrap(),
    ));
    let mut g = Game::new(m, 7, (40, 12)).unwrap();
    assert!(g.bound_keys().contains("l") && g.bound_keys().contains("ctrl+c"));
    let first = g.draw();
    assert_eq!(first[2], 1, "the first frame is whole");
    assert!(g.draw().len() == 3, "nothing changed, no cells");
    let x = |g: &Game| g.app.r.w.s.at(g.app.r.w.s.player.unwrap()).unwrap().x;
    let x0 = x(&g);
    g.push(Event::Key(parse_binding("l").unwrap()));
    assert!(g.has_events());
    g.step(Duration::from_millis(10)).unwrap();
    assert!(!g.has_events());
    assert_eq!(x(&g), x0 + 1);
    while g.next_frame().is_some() {}
    let moved = g.draw();
    assert_eq!(moved[2], 0);
    assert!(moved.len() > 3, "the player's move shows");
    // ctrl+c leaves, and a tab cannot close: a new game in the same window
    g.push(Event::Key(parse_binding("ctrl+c").unwrap()));
    g.step(Duration::from_millis(20)).unwrap();
    assert!(g.quit());
    g.restart().unwrap();
    assert!(!g.quit());
    assert_eq!(x(&g), x0);
    assert_eq!(g.draw()[2], 0, "the window keeps its cells");
}

#[test]
fn mouse_buttons_and_the_wheel_have_the_terminals_names() {
    use rlml_web::keys::{mouse, wheel};
    assert_eq!(mouse(0, false, false, false).unwrap().name(), "click");
    assert_eq!(mouse(1, false, false, false).unwrap().name(), "mclick");
    assert_eq!(mouse(2, false, false, true).unwrap().name(), "shift+rclick");
    assert_eq!(
        mouse(3, false, false, false),
        None,
        "back and forward have no names"
    );
    assert_eq!(wheel(true, false, false, false).name(), "wheel.up");
    assert_eq!(wheel(false, true, false, false).name(), "ctrl+wheel.down");
    for b in [
        mouse(2, false, false, true).unwrap(),
        wheel(false, true, false, false),
    ] {
        assert_eq!(parse_binding(&b.name()).unwrap(), b);
    }
}

#[test]
fn pads_raw_events_go_to_the_worker_as_words() {
    use rlml_app::pad::Raw;
    use rlml_web::pads::{decode, encode};
    for (id, raw) in [
        (0, Raw::Connected),
        (3, Raw::Disconnected),
        (
            1,
            Raw::Button {
                name: "dpad.up".into(),
                down: true,
            },
        ),
        (
            1,
            Raw::Button {
                name: "south".into(),
                down: false,
            },
        ),
        (
            2,
            Raw::Axis {
                name: "lstick.x".into(),
                value: -0.625,
            },
        ),
    ] {
        assert_eq!(decode(&encode(id, &raw)), Some((id, raw)));
    }
    assert_eq!(decode("1 b south"), None);
    assert_eq!(decode("x c"), None);
}

#[test]
fn clicks_hover_and_a_new_size_in_the_workers_loop() {
    let mut f = mini();
    let g = f.game.get_mut("game.rlml").unwrap();
    *g = g.replace("- PLAYER HERO\n", "- PLAYER HERO\n- walk STD.MOVE\n");
    let m = Box::leak(Box::new(rlml_web::bundle::load(&f, "game.rlml").unwrap()));
    let mut g = Game::new(m, 7, (40, 12)).unwrap();
    g.draw();
    let at = |g: &Game| {
        let p = g.app.r.w.s.at(g.app.r.w.s.player.unwrap()).unwrap();
        (p.x, p.y)
    };
    let (x, y) = at(&g);
    let r = g.app.view.map_rect.unwrap();
    let (cx, cy) = g.app.view.camera[&g.app.r.w.s.area_map().unwrap()];
    let (sx, sy) = (r.x + (x + 2 - cx) as usize, r.y + (y - cy) as usize);
    // the pointer's moves count at their last cell, which the hover follows
    g.push(Event::Move { x: 0, y: 0 });
    g.push(Event::Move { x: sx, y: sy });
    g.step(Duration::from_millis(10)).unwrap();
    assert_eq!(g.app.pointer, Some((sx, sy)));
    // a click travels there, a step at a time
    g.push(Event::Press {
        binding: parse_binding("click").unwrap(),
        x: sx,
        y: sy,
    });
    let mut now = 20;
    g.step(Duration::from_millis(now)).unwrap();
    while at(&g) != (x + 2, y) && now < 5000 {
        now += 100;
        g.step(Duration::from_millis(now)).unwrap();
    }
    assert_eq!(at(&g), (x + 2, y), "the travel arrived");
    // a new size: the next frame is whole and of that size
    while g.next_frame().is_some() {}
    g.draw();
    g.push(Event::Resize(50, 16));
    g.step(Duration::from_millis(now + 10)).unwrap();
    let f = g.draw();
    assert_eq!(&f[..3], &[50, 16, 1]);
    // the same size again redraws every cell, as a new cell size needs
    g.push(Event::Resize(50, 16));
    g.step(Duration::from_millis(now + 20)).unwrap();
    assert_eq!(g.draw()[2], 1);
}

#[test]
fn fits_tells_whether_the_layout_holds_in_a_window() {
    // a map of 20x8 cells over a log of 3 rows
    let mut f = mini();
    let ui = f
        .game
        .get("ui/main.rlml")
        .unwrap()
        .replace("- m map\n", "- m map size 20x8\n");
    f.game.insert("ui/main.rlml".into(), ui);
    let m = Box::leak(Box::new(rlml_web::bundle::load(&f, "game.rlml").unwrap()));
    let g = Game::new(m, 7, (40, 12)).unwrap();
    assert!(g.app.fits(20, 11, (400, 300)));
    assert!(g.app.fits(80, 30, (800, 600)));
    assert!(
        !g.app.fits(19, 11, (400, 300)),
        "the map is narrower than written"
    );
    assert!(!g.app.fits(20, 10, (400, 300)), "the log loses a row");
}

/// What OPFS holds after the worker wrote `changes` over `files`.
fn written(
    files: &mut std::collections::BTreeMap<String, String>,
    changes: Vec<(String, Option<String>)>,
) {
    for (path, text) in changes {
        match text {
            Some(t) => {
                files.insert(path, t);
            }
            None => {
                files.remove(&path);
            }
        }
    }
}

#[test]
fn saves_outlive_the_page() {
    use rlml_core::rt::store::Slot;
    let m = Box::leak(Box::new(
        rlml_web::bundle::load(&mini(), "game.rlml").unwrap(),
    ));
    let mut opfs = std::collections::BTreeMap::new();
    // the first page: an empty folder, two waits, then Quit, the pause
    // menu's third item
    let mut g = Game::new(m, 7, (40, 12)).unwrap();
    g.storage(vec![]).unwrap();
    assert!(g.store_changes().is_empty(), "nothing written yet");
    for (i, k) in ["s", "s", "esc", "j", "j", "enter"].iter().enumerate() {
        g.push(Event::Key(parse_binding(k).unwrap()));
        g.step(Duration::from_millis(10 * i as u64 + 10)).unwrap();
    }
    let left = g.app.r.w.s.clone();
    let changes = g.store_changes();
    assert_eq!(
        changes.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
        ["saves/quit"],
        "leaving saved in the data folder's saves/ (D 3.2)"
    );
    written(&mut opfs, changes);
    assert!(g.store_changes().is_empty(), "each change is given once");
    // the page is loaded again: the worker reads the folder before the game starts
    let mut g = Game::new(m, 7, (40, 12)).unwrap();
    g.storage(opfs.clone().into_iter().collect()).unwrap();
    let saves = g.app.saves.as_mut().unwrap();
    assert_eq!(saves.list().len(), 1);
    let save = saves.load(m, Slot::Quit).unwrap();
    let r = rlml_core::rt::run::Runner::load(m, &save).unwrap();
    assert!(
        r.w.s == left,
        "the save of the first page loads as it was left"
    );
    // a tab cannot close: a new game in the same window keeps the folder
    g.restart().unwrap();
    assert_eq!(g.app.saves.as_ref().unwrap().list().len(), 1);
}

/// The scene example published at `kohtaus/` beside the minigame.
fn kohtaus() -> rlml_core::load::MemFiles {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (mut g, mut e) = (vec![], vec![]);
    read_tree(
        &repo.join("esimerkit/kohtaus"),
        &repo.join("esimerkit/kohtaus"),
        &mut g,
    );
    read_tree(&repo, &repo.join("lib"), &mut e);
    rlml_web::bundle::files(g, e)
}

#[test]
fn the_scene_example_plays_in_the_workers_loop() {
    let m = Box::leak(Box::new(
        rlml_web::bundle::load(&kohtaus(), "game.rlml").unwrap(),
    ));
    let mut g = Game::new(m, 7, (60, 24)).unwrap();
    assert!(g.app.r.in_scene(), "the Guardian of the Gates asks a name");
    assert_eq!(g.field(), "", "his line first");
    g.push(Event::Key(parse_binding("enter").unwrap()));
    g.step(Duration::from_millis(10)).unwrap();
    assert_eq!(
        g.field(),
        "text",
        "the name field: the page brings up the keyboard"
    );
    // the keys the page's hidden input sends: letters, a backspace, enter
    for k in ["D", "o", "r", "x", "backspace", "a", "enter"] {
        g.push(Event::Key(parse_binding(k).unwrap()));
    }
    g.step(Duration::from_millis(20)).unwrap();
    assert_eq!(g.field(), "", "answered");
    let me = g.app.r.w.s.player.unwrap();
    assert_eq!(
        g.app
            .r
            .w
            .name_text("fi", &rlml_core::rt::value::Value::Entity(me)),
        "Dora"
    );
    // the spectacles, and Dorothy's turn
    g.push(Event::Key(parse_binding("enter").unwrap()));
    g.step(Duration::from_millis(30)).unwrap();
    assert!(g.app.players_turn());
    // the patrol walks on the rounds while Dorothy waits
    let soldier = |g: &Game| {
        let s = &g.app.r.w.s;
        (0..s.entities.len())
            .find(|&e| s.get(e).alive && s.get(e).kind.ends_with("SOLDIER"))
            .and_then(|e| s.at(e))
    };
    let start = soldier(&g);
    for i in 0..4 {
        g.push(Event::Key(parse_binding("s").unwrap()));
        g.step(Duration::from_millis(100 + i * 100)).unwrap();
        while g.next_frame().is_some() {}
    }
    assert_ne!(soldier(&g), start, "PATROL, a background scene");
}

/// The generation examples draw in the native worker loop
/// (RLML-generointi.md step 7). With `RLML_WEB_DRAW_OUT=DIR` the cells go
/// to `DIR/NAME.json`, to compare with the wasm module's in Node.
#[test]
fn the_generation_examples_draw() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["luolasto", "biomit"] {
        let (mut g, mut e) = (vec![], vec![]);
        let dir = repo.join("esimerkit").join(name);
        read_tree(&dir, &dir, &mut g);
        read_tree(&repo, &repo.join("lib"), &mut e);
        let f = rlml_web::bundle::files(g, e);
        let m = Box::leak(Box::new(rlml_web::bundle::load(&f, "game.rlml").unwrap()));
        let mut game = Game::new(m, 7, (80, 30)).unwrap();
        let mut frames = vec![game.draw()];
        for k in ["l", "l", "j"] {
            game.push(Event::Key(parse_binding(k).unwrap()));
            game.input(Duration::from_millis(10)).unwrap();
            frames.push(game.draw());
        }
        assert_eq!(frames[0][2], 1, "{name}: the first frame is whole");
        assert!(frames[0].len() > 80 * 20, "{name}: the map shows");
        if let Some(out) = std::env::var_os("RLML_WEB_DRAW_OUT") {
            let text = format!(
                "[{}]",
                frames
                    .iter()
                    .map(|f| format!(
                        "[{}]",
                        f.iter()
                            .map(|c| c.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            std::fs::write(Path::new(&out).join(format!("{name}.json")), text).unwrap();
        }
    }
}

/// The Adventure in the browser's game, the yellow dragon beside the
/// castle's start, in a window of `size` cells and `pixels`.
fn adventure_by_the_dragon(size: (usize, usize), pixels: (usize, usize)) -> Game {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let game = repo.join("esimerkit/adventure");
    let (mut gf, mut e) = (vec![], vec![]);
    read_tree(&game, &game, &mut gf);
    read_tree(&repo, &repo.join("lib"), &mut e);
    for (path, text) in gf.iter_mut() {
        if path == "maps/gold.rlml" {
            *text = text
                .replacen(
                    "#..............s...@...k...........i...#\n#......................................#\n",
                    "#..............s...@...k...........i...#\n#.....................Q................#\n",
                    1,
                )
                .replacen(
                    "- @ FLOOR as START\n",
                    "- @ FLOOR as START\n- Q FLOOR with DRAGON.YELLOW\n",
                    1,
                )
                .replace("- D FLOOR with DRAGON.YELLOW\n", "- D FLOOR\n")
                // the yellow dragon fears the gold key: it waits elsewhere
                .replace("- k FLOOR with KEY.GOLD\n", "- k FLOOR\n");
        }
    }
    let f = rlml_web::bundle::files(gf, e);
    let m = Box::leak(Box::new(rlml_web::bundle::load(&f, "game.rlml").unwrap()));
    let mut g = Game::new(m, 7, size).unwrap();
    g.app.pixels = Some(pixels);
    g.app.releases = true;
    g.app.key_releases = true;
    g
}

/// The worker's loop for `ms`: a step when an event came or the wait is
/// over, and the frames drawn.
fn run(g: &mut Game, t: &mut u64, ms: u64) {
    let end = *t + ms;
    while *t < end {
        let w = if g.has_events() {
            0
        } else {
            g.wait().as_millis() as u64
        };
        *t += w.max(1);
        g.step(Duration::from_millis(*t)).unwrap();
        while g.next_frame().is_some() {}
        g.draw();
    }
}

/// A key pressed and let go.
fn tap(g: &mut Game, t: &mut u64, k: &str) {
    g.push(Event::Key(parse_binding(k).unwrap()));
    run(g, t, 80);
    g.push(Event::KeyRelease(parse_binding(k).unwrap()));
    run(g, t, 200);
}

fn menus(g: &Game) -> Vec<String> {
    g.app
        .menus
        .layers
        .iter()
        .map(|l| l.menu.full.clone())
        .collect()
}

/// The Adventure as the worker plays it, the yellow dragon beside the
/// castle's start: each time it swallows the player, the say and then the
/// defeat menu show, and starting again from the castle keeps the player
/// there though a key was held when the dragon struck (M 8).
#[test]
fn the_worker_shows_the_defeat_each_time_the_dragon_swallows() {
    let mut g = adventure_by_the_dragon((60, 30), (1000, 700));
    let mut t = 0u64;
    let place = |g: &Game| g.app.r.w.s.get(g.app.r.w.s.player.unwrap()).place.clone();
    run(&mut g, &mut t, 100);
    // the title's first game, at the normal pace
    for k in ["j", "enter", "enter"] {
        tap(&mut g, &mut t, k);
    }
    let start = place(&g);
    for (round, dir) in ["l", "h", "j", "b"].into_iter().enumerate() {
        // walking, the key held, until the dragon swallows
        g.push(Event::Key(parse_binding(dir).unwrap()));
        let mut n = 0;
        while !g.app.r.in_scene() && n < 100 {
            run(&mut g, &mut t, 100);
            n += 1;
        }
        assert!(g.app.r.in_scene(), "round {round}: swallowed");
        tap(&mut g, &mut t, "enter");
        assert_eq!(menus(&g), ["DEFEAT"], "round {round}");
        tap(&mut g, &mut t, "enter");
        assert!(
            !g.app.r.in_scene() && !g.app.menus.is_open(),
            "round {round}"
        );
        assert_eq!(place(&g), start, "round {round}: back in the castle");
        // the key held from before does not walk on
        run(&mut g, &mut t, 100);
        assert_eq!(place(&g), start, "round {round}: the held key is spent");
        g.push(Event::KeyRelease(parse_binding(dir).unwrap()));
    }
}

#[test]
/// The Adventure as the worker plays it, the yellow dragon beside the
/// castle's start: each time it swallows the player, the say and then the
/// defeat menu show, and starting again from the castle keeps the player
/// there though a key was held when the dragon struck (M 8).

/// On a phone, swallowed: a tap confirms the say, and a tap outside the
/// defeat menu, on the pad, is `back`, which closes it; the scene opens it
/// again while the player is in the belly. Before, the scene ended, and
/// the player stayed in the belly without a turn or a menu. Starting
/// again from it works.
#[test]
fn on_a_phone_a_tap_beside_the_defeat_menu_keeps_it() {
    let mut g = adventure_by_the_dragon((40, 60), (400, 800));
    let mut t = 0u64;
    run(&mut g, &mut t, 100);
    for k in ["j", "enter", "enter"] {
        tap(&mut g, &mut t, k);
    }
    let mut n = 0;
    while !g.app.r.in_scene() && n < 100 {
        run(&mut g, &mut t, 100);
        n += 1;
    }
    assert!(g.app.r.in_scene(), "swallowed");
    let click = |g: &mut Game, t: &mut u64, (x, y): (usize, usize)| {
        g.push(Event::Press {
            binding: parse_binding("click").unwrap(),
            x,
            y,
        });
        run(g, t, 100);
        g.push(Event::Release);
        run(g, t, 100);
    };
    // the pad's menu button, below the map
    let r = g
        .app
        .view
        .buttons
        .iter()
        .find(
            |(_, a)| matches!(a, rlml_app::menu::ItemAction::Open { menu, .. } if menu == "PAUSE"),
        )
        .map(|(r, _)| *r)
        .expect("the phone's pad has a menu button");
    click(&mut g, &mut t, (r.x + 1, r.y));
    assert_eq!(menus(&g), ["DEFEAT"], "the tap confirmed the say");
    click(&mut g, &mut t, (r.x + 1, r.y));
    assert_eq!(menus(&g), ["DEFEAT"], "a tap beside it: the menu again");
    // its first row starts again from the castle
    tap(&mut g, &mut t, "enter");
    let hero = g.app.r.w.s.player.unwrap();
    assert!(g.app.r.w.s.at(hero).is_some(), "out of the belly");
}

/// The minigame with a song and a sample of its own, as `bundle.sh` packs
/// them: the files in `blobs`.
fn mini_with_sound() -> (rlml_core::load::MemFiles, rlml_web::bundle::Blobs) {
    let mut f = mini();
    // its own music is out of the way
    f.game.remove("music/trolls.rlml");
    let g = f.game.get_mut("game.rlml").unwrap();
    *g = g
        .replace("- music MUSIC_NOW\n- tension TENSION_NOW\n", "")
        .replace("include music/*\n", "");
    let main = f.game.get_mut("game.rlml").unwrap();
    main.push_str("\ninclude sound/*\n");
    f.game.insert(
        "sound/sound.rlml".into(),
        "midi \"tune.mid\" as SONG.TUNE\n\naudio \"/samples/tone.ogg\" as SFX.TONE\n".into(),
    );
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rlml-audio/tests/fixtures");
    let mut blobs = rlml_web::bundle::Blobs::new();
    blobs.insert(
        "sound/tune.mid".into(),
        std::fs::read(fixtures.join("tune.mid")).unwrap(),
    );
    blobs.insert(
        "samples/tone.ogg".into(),
        std::fs::read(fixtures.join("tone.ogg")).unwrap(),
    );
    (f, blobs)
}

fn loudness(s: &[f32]) -> f32 {
    s.iter().fold(0.0f32, |a, x| a.max(x.abs()))
}

#[test]
fn base64_reads_as_the_bundler_writes() {
    let b = rlml_web::bundle::base64;
    assert_eq!(b("").unwrap(), b"");
    assert_eq!(b("TQ==").unwrap(), b"M");
    assert_eq!(b("TWE=").unwrap(), b"Ma");
    assert_eq!(b("TWFu").unwrap(), b"Man");
    assert_eq!(b("TWFu\nTWE").unwrap(), b"ManMa");
    assert_eq!(b("/+8=").unwrap(), [0xff, 0xef]);
    assert!(b("T*Fu").is_err());
}

#[test]
fn the_bundles_sound_files_read_from_memory() {
    let (f, blobs) = mini_with_sound();
    let m = rlml_web::bundle::load(&f, "game.rlml").unwrap();
    let bank = rlml_web::bundle::sound(&m, &f, blobs.clone()).unwrap();
    assert!(bank.find_song("SONG.TUNE").is_some());
    assert!(bank.find("SFX.TONE").is_some());
    // the STD's library comes with it
    assert!(bank.find("STD.SFX.STEP").is_some());
    // a file the bundle lacks is an error, by the game's file and line
    let mut less = blobs;
    less.remove("samples/tone.ogg");
    let e = rlml_web::bundle::sound(&m, &f, less).unwrap_err();
    assert!(e.contains("sound/sound.rlml:3"), "{e}");
}

#[test]
fn the_worker_renders_the_games_sound() {
    use rlml_app::sound::Cue;
    let (f, blobs) = mini_with_sound();
    let m = Box::leak(Box::new(rlml_web::bundle::load(&f, "game.rlml").unwrap()));
    let bank = rlml_web::bundle::sound(m, &f, blobs).unwrap();
    let mut g = Game::new(m, 7, (40, 12)).unwrap();
    assert!(!g.has_sound());
    g.set_sound(bank);
    assert!(g.has_sound());
    let tone = || Cue::Play {
        sound: "SFX.TONE".into(),
        gain: 1.0,
        pan: 0.0,
        pitch: 0.0,
        handle: None,
        far: false,
    };
    // before the page may sound, a one-off sound is dropped: it would
    // play late, with all the others
    g.app.play_cues(vec![tone()]);
    assert_eq!(loudness(&g.render(4410)), 0.0);
    // from the first piece on, it plays
    g.app.play_cues(vec![tone()]);
    assert!(loudness(&g.render(4410)) > 0.01);
    // the music set before the sound starts plays once it does
    let (f, blobs) = mini_with_sound();
    let bank = rlml_web::bundle::sound(m, &f, blobs).unwrap();
    let mut g = Game::new(m, 7, (40, 12)).unwrap();
    g.set_sound(bank);
    g.app
        .play_cues(vec![Cue::Music(Some("SONG.TUNE".into()), 0.0, 0.0)]);
    let song = g.render(44100);
    assert!(loudness(&song) > 0.01);
    // and plays on in a new game
    g.restart().unwrap();
    assert!(g.has_sound());
    assert_eq!(g.render(1024).len(), 2048);
}

/// The scene example's song sings in the browser: another worker renders
/// the singing and the game's takes it.
#[test]
fn the_scene_examples_song_is_sung_by_another_worker() {
    let files = kohtaus();
    let m = Box::leak(Box::new(
        rlml_web::bundle::load(&files, "game.rlml").unwrap(),
    ));
    let song =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../esimerkit/kohtaus/audio/vihreahiha.kar");
    let bank = || {
        let mut blobs = rlml_web::bundle::Blobs::new();
        blobs.insert("audio/vihreahiha.kar".into(), std::fs::read(&song).unwrap());
        rlml_web::bundle::sound(m, &files, blobs).unwrap()
    };
    let i = bank().find_song("SONG.GREENSLEEVES").unwrap();
    // two copies, as the two workers have: one renders, one is fed
    let mut singer = rlml_web::game::Singer::new(bank());
    let fed = bank().songs[i].singing.clone().unwrap();
    let mut pieces = 0;
    loop {
        let (values, done) = singer.next(i);
        fed.feed(&values, done);
        pieces += 1;
        if done {
            break;
        }
    }
    assert!(pieces > 10 && fed.ready());
    let whole = bank().songs[i].singing.clone().unwrap();
    whole.finish();
    assert!(whole.rendered(0) == fed.rendered(0), "the same samples");
}

/// The scene example's speakers are rendered by another worker: the
/// Wizard's line is asked for, waits for its samples, and speaks.
#[test]
fn the_scene_examples_lines_are_rendered_by_another_worker() {
    let files = kohtaus();
    let m = Box::leak(Box::new(
        rlml_web::bundle::load(&files, "game.rlml").unwrap(),
    ));
    let mut blobs = rlml_web::bundle::Blobs::new();
    let song =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../esimerkit/kohtaus/audio/vihreahiha.kar");
    blobs.insert("audio/vihreahiha.kar".into(), std::fs::read(song).unwrap());
    let bank = rlml_web::bundle::sound(m, &files, blobs).unwrap();
    let mut g = Game::new(m, 7, (60, 24)).unwrap();
    assert!(!g.speaks(), "no sound yet");
    g.set_sound(bank.clone());
    assert!(g.speaks());
    // the page may sound: before that a line is not spoken at all
    g.render(64);
    // past the Guardian of the Gates, and to the Wizard
    let mut t = 0;
    for k in ["enter", "D", "enter", "enter", "k", "k", "k"] {
        g.push(Event::Key(parse_binding(k).unwrap()));
        for _ in 0..20 {
            t += 50;
            g.step(Duration::from_millis(t)).unwrap();
        }
    }
    let line = std::iter::from_fn(|| g.next_line())
        .last()
        .expect("the Wizard's line");
    assert_eq!(line.voice, "VOICE.OZ");
    assert!(!line.text.is_empty());
    let there = rlml_web::game::Singer::new(bank).line(&line.voice, &line.text);
    assert!(there.len() > 44_100 / 2, "{}", there.len());
    // the worker for the lines ended: the line is rendered here instead
    assert!(g.speak_here());
    assert!(!g.speak_here(), "once");
    g.feed_line(line.id, &there);
    g.step(Duration::from_millis(t + 50)).unwrap();
    let peak = |g: &mut Game| g.render(11_025).iter().fold(0.0f32, |m, x| m.max(x.abs()));
    // the song has hardly begun: this is the Wizard
    assert!(peak(&mut g) > 0.1);
}
