//! `rlml check GAME` loads a game and reports load errors and warnings
//! (M 2). The engine library is found with `--lib DIR`, the `RLML_LIB`
//! environment variable or the `lib` folder next to the workspace.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rlml_core::load::{Files, Root};
use rlml_core::model::Kind;

mod audio;
mod mapeditor;
mod server;

#[derive(Clone)]
struct DiskFiles {
    game: PathBuf,
    engine: Option<PathBuf>,
    /// The player's data folder, whose `overrides/` `play` reads (D 3.2).
    user: Option<PathBuf>,
}

impl DiskFiles {
    fn root(&self, root: Root) -> Option<&Path> {
        match root {
            Root::Game => Some(&self.game),
            Root::Engine => self.engine.as_deref(),
            Root::User => self.user.as_deref(),
        }
    }
}

/// Development mode's files: the game read again with the mods chosen,
/// and the mods in its `dev/` folder (M 5.7, D 3.6).
struct Dev {
    files: DiskFiles,
    main: String,
    overrides: bool,
}

impl<'m> rlml_tui::term::DevFiles<'m> for Dev {
    fn reload(&mut self, mods: &[String]) -> Result<&'m rlml_core::model::Model, Vec<String>> {
        let layers = rlml_core::load::Layers {
            mods: mods.to_vec(),
            overrides: self.overrides,
        };
        let (m, report) = rlml_core::check_game_with(&self.files, &self.main, &layers);
        if report.has_errors() {
            return Err(report.errors().map(|d| d.to_string()).collect());
        }
        // the game borrows each model it plays, so a model read stays
        let m: &'static rlml_core::model::Model = Box::leak(Box::new(m));
        Ok(m)
    }

    fn mods(&mut self) -> Vec<(String, String)> {
        let Ok(entries) = std::fs::read_dir(self.files.game.join("dev")) else {
            return vec![];
        };
        let mut out: Vec<(String, String)> = entries
            .flatten()
            .filter(|e| e.path().is_dir())
            // the archive and other hidden folders are no mods
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                !n.starts_with('.') && !n.starts_with('_')
            })
            .map(|e| {
                let folder = e.file_name().to_string_lossy().to_string();
                // the header's `about`, read as the line it is
                let about = std::fs::read_to_string(e.path().join("mod.rlml"))
                    .ok()
                    .and_then(|t| {
                        t.lines().find_map(|l| {
                            l.trim()
                                .strip_prefix("- about ")
                                .map(|a| a.trim_matches('"').to_string())
                        })
                    })
                    .unwrap_or_default();
                (folder, about)
            })
            .collect();
        out.sort();
        out
    }

    fn write_mod(&mut self, folder: &str, rows: &str) -> Result<String, String> {
        let ok = !folder.is_empty()
            && folder
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !ok {
            return Err(format!("`{folder}` is no mod's folder name"));
        }
        let dir = self.files.game.join("dev").join(folder);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let header = dir.join("mod.rlml");
        if !header.exists() {
            let text = format!(
                "mod {}\n- about \"Inspectorin muutokset.\"\n",
                folder.to_uppercase().replace('-', "_")
            );
            std::fs::write(&header, text).map_err(|e| e.to_string())?;
        }
        let file = dir.join("inspector.rlml");
        let mut text = std::fs::read_to_string(&file).unwrap_or_default();
        if !text.is_empty() && !text.ends_with("\n\n") {
            text.push('\n');
        }
        text.push_str(rows);
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        Ok(format!("dev/{folder}/inspector.rlml"))
    }
}

/// The circuit's bank from the game's files in load order (D 12); its
/// errors and warnings go into `report`.
fn game_sound(
    files: &DiskFiles,
    model: &rlml_core::model::Model,
    report: &mut rlml_core::error::Report,
) -> rlml_audio::bank::Bank {
    let list: Vec<_> = model
        .files
        .iter()
        .filter_map(|p| {
            let path = files.root(p.root)?.join(&p.path);
            let src = std::fs::read_to_string(&path).ok()?;
            let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
            Some(rlml_tui::sound::game_file(p.display(), src, dir))
        })
        .collect();
    let read = rlml_tui::sound::read_game(&list, &files.game);
    let main = list.first().map(|f| f.name.clone()).unwrap_or_default();
    for n in &read.errors {
        let file = if n.file.is_empty() { &main } else { &n.file };
        report.error(file, n.line, n.text.clone());
    }
    for n in &read.warnings {
        let file = if n.file.is_empty() { &main } else { &n.file };
        report.warning(file, n.line, n.text.clone());
    }
    read.bank
}

impl Files for DiskFiles {
    fn read(&self, root: Root, path: &str) -> Option<String> {
        let p = self.root(root)?.join(path);
        if !p.is_file() {
            return None;
        }
        std::fs::read_to_string(p).ok()
    }

    fn list(&self, root: Root, dir: &str) -> Option<Vec<String>> {
        let entries = std::fs::read_dir(self.root(root)?.join(dir)).ok()?;
        let mut out = Vec::new();
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() {
                out.push(format!("{name}/"))
            } else {
                out.push(name)
            }
        }
        Some(out)
    }
}

const USAGE: &str = "usage: rlml check GAME [--lib DIR]
       rlml run GAME [--seed N] [--choice KEY] [--keys \"KEY KEY …\"] [--log-out FILE] [--break FILE:LINE …] [--lib DIR]
       rlml play GAME [--seed N] [--log-out FILE] [--data DIR] [--mute] [--dev [--break FILE:LINE …]] [--lib DIR]
                [--window [--font FONT] [--zoom N]]
       (every command also takes --mod NAME, again for more mods)
       rlml replay GAME LOG [--lib DIR]
       rlml inspect GAME [--seed N] [--choice KEY] [--keys \"KEY …\"] [--set PATH=VALUE …] [PATH …] [--lib DIR]
       rlml bench GAME [--seed N] [--choice KEY] [--keys \"KEY …\" | --keys-file FILE] [--repeat N] [--lib DIR]
       rlml mod export GAME NAME [--dry-run] [--lib DIR]
       rlml mod merge GAME NAME [--dry-run] [--yes] [--lib DIR]
       rlml gen GAME MAP [--seed N] [--set NAME=VALUE …] [--show NAME] [--samples N] [--json] [--lib DIR]
       rlml mapeditor GAME [MAP | --new NAME [--size WxH] [--file PATH]] [--editor EDITOR]
                [--port N] [--app DIR] [--no-open] [--lib DIR]
       rlml audio FILE [SOUND [-o OUT.wav|OUT.ogg] [--play] [--singing] [--room ROOM] [--seconds N] [--seed N]
                [--cue \"TIME PART [now|beat|bar|end] | TIME tension N | TIME stinger SONG [beat|bar|end], …\"] | --list]

check loads the game and reports load errors and warnings (M 2).
audio renders the sound effect SOUND of FILE at 44.1 kHz into a 16-bit
stereo WAV file (SOUND.wav by default) without an audio device; without
SOUND or with --list it lists the effects. A loop plays as the ambience
for --seconds (10 by default), an effect until it ends; --room puts the
reverb of ROOM around it. --play plays it through the audio device at
44.1 kHz instead of writing a file (and writes one too with -o). --cue
changes the parts of the suite SOUND at the times, as a game would, and
tells where each file started (`--cue \"6.3s FIGHT, 20s WON\"`);
`TIME tension N` sets the tension that its layers follow, 0 until then. It reads the sound blocks of
D 12 that the circuit plays so far (RLML-aanipiiri).
gen makes the generated map MAP alone and prints it in the game's ASCII
style, with its attempts and rejections (RS 8.5). --set gives a
generator parameter instead of the map line's (`--set wet=70%`), --show
prints a local of the chosen attempt or a map variable, a field as
digits 0-9 and an area as `#`. --samples N makes N maps from the seed
on, one seed after another, and prints the share of rejections by `require` line, how the
maps were chosen and the scores. --json prints the map, its figures,
heights and locals as Kartografi reads them (MAP may be a generator).
run plays a new game without a screen: each key is one player's turn,
and the map, HP and log are printed after it. Keys are the key names of
the game's `keys` contexts, separated by spaces (`l l > j`). An open
menu takes its rows by number from 1, esc goes back and enter closes it.
play plays a new game in the terminal: the game's keys, esc for its
pause menu where it binds one, ctrl+c to leave at once. Without --seed
(or the game block's `seed`) a new game takes a seed of its own, which
play prints, so --seed N plays the same game again; the other commands
start from seed 1. A runtime error
ends the game and is printed after the terminal is restored.
--window plays in a window of its own instead of the terminal, when rlml
is built with `--features window` (SDL3). --font is dos8x16 (the
default), dos8x8 or a PNG picture of a font: 16 x 16 characters in the
order of code page 437, or as the .char file beside it tells. --zoom is
the size of a font pixel, 2 by default. The window takes no --break.
--log-out writes the session's input log (M 4.4) to FILE; with play it
is the last game's log, written also when a runtime error ends it.
play keeps the game's saves (DIR/saves) and profile (DIR/profile) in
DIR, by default the user data folder's rlml/GAME (~/.local/share on
Linux). --dev is development mode: f12 opens the inspector over the
game, which stands while it is open, f5 reads and checks the files
again and goes on with them between actions (M 5.7), and f6 lists the
mods in dev/ to switch on and off.
--break FILE:LINE stops before the statement on that line of the
game's RogueScript (M 5.7); a line without one moves to the next. In
play --dev the stop shows the source, the calls and the body's names:
c continues, s steps into, n over and o out, and : reads a path of the
state. The inspector's : line takes break FILE:LINE, unbreak FILE:LINE
and breaks too. In run each stop is a line before the key's frame.
--mod NAME loads the mod in dev/NAME/ after the game's own files, in
the order given (D 3.6). play also reads the player's overrides/ in
its data folder (D 3.2); the other commands do not.
replay plays an input log and prints a transcript as run does: the
frame after each row of the log.
inspect plays the keys as run does and prints the game's state at each
PATH (RLML-kehitystyokalut.md step 3): game, maps, map.NAME, entities,
entity#N, seats, wait, wait#N or scenes, and below them by name, as
game.turn or entity#12.HP.now. Without a PATH it lists the roots.
--set writes VALUE at PATH after the keys, as the inspector's `:`
line does (M 5.7): a field of game's or an entity's component, or
wait#N.locals.NAME. In the inspector, `PATH = VALUE > MOD` also adds
the entity's definition's patch row to dev/MOD/inspector.rlml.
mod export takes the mod in dev/NAME/ into the game (D 3.6): its files
go to mods/NAME/ without the `mod` header, the main file gets
`include mods/NAME/**` at its end, and the mod's folder moves to
dev/.arkisto/. The game is loaded first with the mod and as exported,
and nothing is written if their definitions differ. --dry-run shows
what would be written.
mod merge writes the mod's patch rows into the rows they change (D 3.6):
only the changed part of a row, drop removes its line, and a new row
follows the block's last. What cannot be merged so (new definitions,
RogueScript, rows of the engine's library) is exported as export does.
The game is loaded with the mod and as merged first; the diff is shown
and written only when answered y, or with --yes.
mapeditor edits the game's maps (RLML-kartografi.md K11). The editor is
--editor, then the RLML_MAPEDITOR environment variable, then kartografi.
text is $VISUAL, $EDITOR or vi, and any other word is a command, such as
nano or \"code --wait\". A text editor edits one map: its block (header,
drawing and the map's sections) opens as a temporary file, and when the
editor closes, the block is checked with the whole game and written in
place of the old one; the rest of the file stays as it was. A map with
errors asks to edit again, discard or save anyway; without a terminal it
is discarded and kept in the temporary file. Without MAP the maps are
listed to choose from. --new NAME makes a map: a walled floor of --size
(20x10) with the game's wall and floor tiles opens in the editor and
goes to the end of --file, by default maps/name.rlml, which the game
must load.
kartografi serves Kartografi's files (--app, RLML_KARTOGRAFI or
kartografi next to this workspace) and an API on the game's maps at
http://127.0.0.1:PORT (--port, by default a free one), and opens the
address in the browser unless --no-open. The address holds a token; the
server writes only the game's .rlml, .md, .svg and .png files, and a map
only after the whole game is checked with it. kartografi-term comes
later.
bench plays the keys as run does, --repeat times, without drawing, and
prints how long loading and playing took. Built with `--features
stats`, it also prints the interpreter's counters: statements, body
copies, name lookups, calls, events and handlers. --keys-file reads the
keys from FILE, as the playthrough tests keep them.

GAME is the game's main file or its folder (then game.rlml, game.md or
game.rlml.md). The engine library holds lib/std.rlml; it is found with
--lib, the RLML_LIB environment variable or next to this workspace.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut game = None;
    let mut lib = std::env::var_os("RLML_LIB").map(PathBuf::from);
    let mut seed: Option<u64> = None;
    let mut keys = String::new();
    let mut log_out: Option<PathBuf> = None;
    let mut choice: Option<String> = None;
    let mut log_in: Option<PathBuf> = None;
    let mut data: Option<PathBuf> = None;
    let mut i = 0;
    let command = args.first().cloned().unwrap_or_default();
    if command == "audio" {
        return audio::main(&args[1..]);
    }
    let mut repeat: u32 = 1;
    let mut paths: Vec<String> = vec![];
    let mut mods: Vec<String> = vec![];
    let mut dev = false;
    let mut mute = false;
    let mut window = false;
    let mut font: Option<String> = None;
    let mut zoom: Option<usize> = None;
    let mut sets: Vec<(String, String)> = vec![];
    let mut breaks: Vec<String> = vec![];
    let mut sub: Option<String> = None;
    let mut mod_name: Option<String> = None;
    let mut dry_run = false;
    let mut yes = false;
    let mut editor: Option<String> = None;
    let mut map_name: Option<String> = None;
    let mut new_map: Option<String> = None;
    let mut new_size: (usize, usize) = (20, 10);
    let mut new_file: Option<String> = None;
    let mut port: u16 = 0;
    let mut app: Option<PathBuf> = None;
    let mut open = true;
    let mut show: Option<String> = None;
    let mut samples: u32 = 0;
    let mut json = false;
    if ![
        "check",
        "run",
        "play",
        "replay",
        "bench",
        "inspect",
        "mod",
        "mapeditor",
        "gen",
    ]
    .contains(&command.as_str())
    {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    i += 1;
    while i < args.len() {
        match args[i].as_str() {
            "--lib" if i + 1 < args.len() => {
                lib = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--seed" if command != "check" && i + 1 < args.len() => {
                match args[i + 1].parse() {
                    Ok(n) => seed = Some(n),
                    Err(_) => {
                        eprintln!("--seed takes a number");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            "--log-out" if (command == "run" || command == "play") && i + 1 < args.len() => {
                log_out = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--choice"
                if ["run", "bench", "inspect"].contains(&command.as_str())
                    && i + 1 < args.len() =>
            {
                choice = Some(args[i + 1].clone());
                i += 1;
            }
            "--dev" if command == "play" => dev = true,
            "--mute" if command == "play" => mute = true,
            "--window" if command == "play" => window = true,
            "--font" if command == "play" && i + 1 < args.len() => {
                font = Some(args[i + 1].clone());
                i += 1;
            }
            "--zoom" if command == "play" && i + 1 < args.len() => {
                match args[i + 1].parse() {
                    Ok(n) if (1..=16).contains(&n) => zoom = Some(n),
                    _ => {
                        eprintln!("--zoom takes a number from 1 to 16");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            "--mod" if i + 1 < args.len() => {
                mods.push(args[i + 1].clone());
                i += 1;
            }
            "--data" if command == "play" && i + 1 < args.len() => {
                data = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--keys"
                if ["run", "bench", "inspect"].contains(&command.as_str())
                    && i + 1 < args.len() =>
            {
                keys = args[i + 1].clone();
                i += 1;
            }
            "--keys-file" if command == "bench" && i + 1 < args.len() => {
                match std::fs::read_to_string(&args[i + 1]) {
                    Ok(k) => keys = k,
                    Err(e) => {
                        eprintln!("{}: {e}", args[i + 1]);
                        return ExitCode::FAILURE;
                    }
                }
                i += 1;
            }
            "--repeat" if command == "bench" && i + 1 < args.len() => {
                match args[i + 1].parse() {
                    Ok(n) if n >= 1 => repeat = n,
                    _ => {
                        eprintln!("--repeat takes a number from 1");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            "--json" if command == "gen" => json = true,
            "--show" if command == "gen" && i + 1 < args.len() => {
                show = Some(args[i + 1].clone());
                i += 1;
            }
            "--samples" if command == "gen" && i + 1 < args.len() => {
                match args[i + 1].parse() {
                    Ok(n) if n >= 1 => samples = n,
                    _ => {
                        eprintln!("--samples takes a number from 1");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            "--set" if (command == "inspect" || command == "gen") && i + 1 < args.len() => {
                let Some((p, v)) = args[i + 1].split_once('=') else {
                    eprintln!("--set takes PATH=VALUE");
                    return ExitCode::from(2);
                };
                sets.push((p.trim().to_string(), v.trim().to_string()));
                i += 1;
            }
            "--break" if (command == "run" || command == "play") && i + 1 < args.len() => {
                breaks.push(args[i + 1].clone());
                i += 1;
            }
            "--editor" if command == "mapeditor" && i + 1 < args.len() => {
                editor = Some(args[i + 1].clone());
                i += 1;
            }
            "--new" if command == "mapeditor" && i + 1 < args.len() => {
                new_map = Some(args[i + 1].clone());
                i += 1;
            }
            "--size" if command == "mapeditor" && i + 1 < args.len() => {
                let size = args[i + 1]
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|&(w, h): &(usize, usize)| {
                        (3..=1000).contains(&w) && (3..=1000).contains(&h)
                    });
                match size {
                    Some(s) => new_size = s,
                    None => {
                        eprintln!("--size takes WxH, each 3 to 1000, such as 20x10");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            "--port" if command == "mapeditor" && i + 1 < args.len() => {
                match args[i + 1].parse() {
                    Ok(n) => port = n,
                    Err(_) => {
                        eprintln!("--port takes a port number");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            "--app" if command == "mapeditor" && i + 1 < args.len() => {
                app = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--no-open" if command == "mapeditor" => open = false,
            "--file" if command == "mapeditor" && i + 1 < args.len() => {
                new_file = Some(args[i + 1].clone());
                i += 1;
            }
            a if command == "gen"
                && game.is_some()
                && map_name.is_none()
                && !a.starts_with('-') =>
            {
                map_name = Some(a.to_string())
            }
            a if command == "mapeditor"
                && game.is_some()
                && map_name.is_none()
                && !a.starts_with('-') =>
            {
                map_name = Some(a.to_string())
            }
            "--dry-run" if command == "mod" => dry_run = true,
            "--yes" if command == "mod" => yes = true,
            a if command == "mod" && sub.is_none() && !a.starts_with('-') => {
                if a != "export" && a != "merge" {
                    eprintln!("rlml mod takes export or merge\n\n{USAGE}");
                    return ExitCode::from(2);
                }
                sub = Some(a.to_string())
            }
            a if command == "mod"
                && game.is_some()
                && mod_name.is_none()
                && !a.starts_with('-') =>
            {
                mod_name = Some(a.to_string())
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            a if game.is_none() && !a.starts_with('-') => game = Some(PathBuf::from(a)),
            a if command == "inspect" && !a.starts_with('-') => paths.push(a.to_string()),
            a if command == "replay" && log_in.is_none() && !a.starts_with('-') => {
                log_in = Some(PathBuf::from(a))
            }
            a => {
                eprintln!("unexpected argument `{a}`\n\n{USAGE}");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }
    let Some(game) = game else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if !window && (font.is_some() || zoom.is_some()) {
        eprintln!("--font and --zoom go with --window");
        return ExitCode::from(2);
    }
    if window && !breaks.is_empty() {
        eprintln!("--break stops in the terminal: leave --window out");
        return ExitCode::from(2);
    }
    if window && !cfg!(feature = "window") {
        eprintln!(
            "this rlml has no window: build it with `cargo build -p rlml --features window` (README, Pelaaminen)"
        );
        return ExitCode::from(2);
    }
    // a new game without `--seed` takes a seed of its own when played
    // (M 5.1); the other commands are reproducible from 1
    let seed = seed.unwrap_or_else(|| if command == "play" { random_seed() } else { 1 });
    let (root, main) = if game.is_dir() {
        let main = ["game.rlml", "game.rlml.md", "game.md"]
            .into_iter()
            .find(|m| game.join(m).is_file());
        match main {
            Some(m) => (game.clone(), m.to_string()),
            None => {
                eprintln!("{}: no game.rlml, game.rlml.md or game.md", game.display());
                return ExitCode::from(2);
            }
        }
    } else {
        let root = game.parent().map(Path::to_path_buf).unwrap_or_default();
        (
            root,
            game.file_name().unwrap().to_string_lossy().to_string(),
        )
    };
    // the workspace's own `lib` folder holds the standard library
    let engine = lib.or_else(|| {
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .filter(|p| p.join("lib/std.rlml").is_file())
    });
    let mut files = DiskFiles {
        game: root,
        engine,
        user: None,
    };
    if command == "mapeditor" {
        let chosen = match mapeditor::choose(editor.as_deref(), |k| std::env::var(k).ok()) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::from(2);
            }
        };
        let root = files.game.clone();
        if chosen == mapeditor::Editor::Kartografi {
            if new_map.is_some() {
                eprintln!(
                    "--new goes with a text editor; Kartografi makes new maps on its own page"
                );
                return ExitCode::from(2);
            }
            let Some(app) = server::app_dir(app) else {
                eprintln!(
                    "no Kartografi found: give --app DIR or RLML_KARTOGRAFI, or use --editor text"
                );
                return ExitCode::from(2);
            };
            let setup = server::Setup {
                port,
                app,
                map: map_name.clone(),
                open,
            };
            return server::run(&files, &root, &main, setup);
        }
        let new = new_map.map(|name| mapeditor::NewMap {
            name,
            size: new_size,
            file: new_file.clone(),
        });
        if new.is_none() && new_file.is_some() {
            eprintln!("--file goes with --new");
            return ExitCode::from(2);
        }
        return mapeditor::run(&files, &root, &main, map_name.as_deref(), new, chosen);
    }
    if command == "mod" {
        let Some(name) = mod_name else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        if sub.as_deref() == Some("merge") {
            return mod_merge(&files, &main, &name, dry_run, yes);
        }
        return mod_export(&files, &main, &name, dry_run);
    }
    let mut layers = rlml_core::load::Layers {
        mods: mods.clone(),
        overrides: false,
    };
    let loading = std::time::Instant::now();
    let (mut model, mut report) = rlml_core::check_game_with(&files, &main, &layers);
    let loaded = loading.elapsed();
    // the sound circuit reads its own blocks from the same files (D 12):
    // `check` and `play` tell of its errors
    let sound = (["check", "play"].contains(&command.as_str()) && !report.has_errors())
        .then(|| game_sound(&files, &model, &mut report));
    // `play` reads the player's overrides/ too (D 3.2): the game's name
    // tells where its data folder is
    if command == "play" && !report.has_errors() {
        let game_name = model
            .named_game()
            .map(|g| g.name.clone())
            .unwrap_or_default();
        files.user = data
            .clone()
            .or_else(|| rlml_tui::saves::user_data(&game_name));
        if files
            .user
            .as_ref()
            .is_some_and(|u| u.join("overrides").is_dir())
        {
            layers.overrides = true;
            (model, report) = rlml_core::check_game_with(&files, &main, &layers);
        }
    }
    if command == "play" {
        if report.has_errors() {
            for d in report.errors() {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
        let game_name = model
            .named_game()
            .map(|g| g.name.clone())
            .unwrap_or_default();
        let data = data.or_else(|| rlml_tui::saves::user_data(&game_name));
        // development mode: f5 reads and checks the files again and f6
        // switches mods (M 5.7, D 3.6)
        if !breaks.is_empty() && !dev {
            eprintln!("--break with play needs --dev");
            return ExitCode::from(2);
        }
        // breakpoints and `:break` in development mode (M 5.7): the stop
        // shows the source from the game's files
        let debug = dev.then(|| {
            let root = files.game.clone();
            let engine = files.engine.clone();
            rlml_tui::term::DebugSetup {
                breaks: breaks.clone(),
                source: Box::new(move |name: &str| {
                    let path = match name.strip_prefix("<engine>/") {
                        Some(p) => engine.as_ref()?.join(p),
                        None => root.join(name),
                    };
                    std::fs::read_to_string(path).ok()
                }),
            }
        });
        let sound_files = files.clone();
        let reloader: Option<rlml_tui::term::Reloader<'_>> = dev.then(|| {
            Box::new(Dev {
                files,
                main: main.clone(),
                overrides: layers.overrides,
            }) as rlml_tui::term::Reloader<'_>
        });
        // the seed stays on the screen after the game, to play it again
        eprintln!(
            "seed {seed} (rlml play {} --seed {seed} plays it again)",
            game.display()
        );
        // the device opens before the terminal is taken, so what it says
        // stays readable
        let out: Option<Box<dyn rlml_tui::sound::SoundOut>> = match sound {
            Some(bank) if !mute && !bank.sfx.is_empty() => {
                match rlml_tui::sound::open(bank, seed) {
                    Ok(d) => {
                        // `f5` reads the sounds from the same files
                        let d = d.with_reader(Box::new(move |m| {
                            let mut report = rlml_core::error::Report::default();
                            let bank = game_sound(&sound_files, m, &mut report);
                            match report.errors().next() {
                                Some(e) => Err(e.to_string()),
                                None => Ok(bank),
                            }
                        }));
                        eprintln!("sound on {} (--mute plays silently)", d.circuit().name);
                        Some(Box::new(d))
                    }
                    Err(e) => {
                        eprintln!("no sound: {e}");
                        None
                    }
                }
            }
            _ => None,
        };
        #[cfg(feature = "window")]
        if window {
            let setup = rlml_sdl::window::Setup {
                title: game_name,
                font: font.unwrap_or_else(|| "dos8x16".into()),
                zoom: zoom.unwrap_or(2),
            };
            return match rlml_sdl::window::play(
                &model,
                seed,
                setup,
                log_out.as_deref(),
                data.as_deref(),
                reloader,
                out,
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            };
        }
        return match rlml_tui::term::play(
            &model,
            seed,
            log_out.as_deref(),
            data.as_deref(),
            reloader,
            debug,
            out,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if command == "gen" {
        if report.has_errors() {
            for d in report.errors() {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
        let Some(map) = map_name else {
            eprintln!("gen needs a map\n\n{USAGE}");
            return ExitCode::from(2);
        };
        // the structure Kartografi reads, also from the wasm module
        // (RLML-kartografi.md step 3b)
        if json {
            let shown: Vec<String> = show.iter().cloned().collect();
            println!(
                "{}",
                rlml_core::carto::generate_json(&files, &main, &map, &sets, seed, &shown)
            );
            return ExitCode::SUCCESS;
        }
        let set: Vec<(String, rlml_core::rt::value::Value)> = sets
            .iter()
            .map(|(k, v)| (k.clone(), rlml_core::rt::generate::literal(&model, v)))
            .collect();
        return match generate(&model, &map, seed, &set, show.as_deref(), samples) {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprint!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if command == "run" {
        if report.has_errors() {
            for d in report.errors() {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
        let keys: Vec<&str> = keys.split_whitespace().collect();
        return match rlml_core::rt::play::transcript_with(
            &model,
            seed,
            choice.as_deref(),
            &keys,
            &breaks,
        ) {
            Ok((t, log)) => {
                print!("{t}");
                if let Some(path) = &log_out
                    && let Err(e) = write_log(path, &log)
                {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if command == "inspect" {
        if report.has_errors() {
            for d in report.errors() {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
        let keys: Vec<&str> = keys.split_whitespace().collect();
        let run = || -> Result<(String, bool), String> {
            let mut s =
                rlml_core::rt::play::Session::start_choice(&model, seed, choice.as_deref())?;
            for k in &keys {
                s.press(k)?;
            }
            for (p, v) in &sets {
                s.r.inspect_set(p, v)?;
            }
            let mut out = String::new();
            let mut failed = false;
            let paths = if paths.is_empty() {
                vec![String::new()]
            } else {
                paths.clone()
            };
            for p in paths {
                match s.r.inspect(&p) {
                    Ok(node) => {
                        for line in node.lines(&p) {
                            out.push_str(&line);
                            out.push('\n');
                        }
                    }
                    // a wrong path is told in its place, and the rest go on
                    Err(e) => {
                        failed = true;
                        out.push_str(&format!("{e}\n"));
                    }
                }
            }
            Ok((out, failed))
        };
        return match run() {
            Ok((text, failed)) => {
                print!("{text}");
                if failed {
                    ExitCode::FAILURE
                } else {
                    ExitCode::SUCCESS
                }
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if command == "bench" {
        if report.has_errors() {
            for d in report.errors() {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
        let keys: Vec<&str> = keys.split_whitespace().collect();
        return match bench(&model, seed, choice.as_deref(), &keys, repeat, loaded) {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if command == "replay" {
        if report.has_errors() {
            for d in report.errors() {
                eprintln!("{d}");
            }
            return ExitCode::FAILURE;
        }
        let Some(path) = log_in else {
            eprintln!("replay needs an input log\n\n{USAGE}");
            return ExitCode::from(2);
        };
        let log = match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| rlml_core::rt::input::InputLog::read(&t))
        {
            Ok(l) => l,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        };
        return match rlml_core::rt::play::replay_transcript(&model, &log) {
            Ok(t) => {
                print!("{t}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    for d in &report.0 {
        println!("{d}");
    }
    let errors = report.errors().count();
    let warnings = report.warnings().count();
    if errors == 0 {
        let count = |k: Kind| model.defs.values().filter(|d| d.kind == k).count();
        println!(
            "ok: {} files, {} entities, {} components, {} maps, {} commands, {} handlers, {} languages",
            model.files.len(),
            count(Kind::Entity),
            count(Kind::Component),
            count(Kind::Map),
            count(Kind::Command),
            model
                .code
                .iter()
                .filter(|d| d.kind == rlml_core::rogue::DeclKind::Handler)
                .count(),
            model
                .languages
                .iter()
                .map(|f| f.language.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
        );
    }
    println!("{errors} errors, {warnings} warnings");
    if errors == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn write_log(path: &Path, log: &rlml_core::rt::input::InputLog) -> Result<(), String> {
    let text = log.write()?;
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `rlml bench`: the keys `repeat` times from a new game, timed, and the
/// interpreter's counters when built with them (RLML-kehitystyokalut.md
/// step 1).
fn bench(
    m: &rlml_core::model::Model,
    seed: u64,
    choice: Option<&str>,
    keys: &[&str],
    repeat: u32,
    loaded: std::time::Duration,
) -> Result<String, String> {
    use rlml_core::rt::stats;
    let starting = std::time::Instant::now();
    let mut s = rlml_core::rt::play::Session::start_choice(m, seed, choice)?;
    let started = starting.elapsed();
    stats::reset();
    let playing = std::time::Instant::now();
    for _ in 0..repeat {
        for k in keys {
            s.press(k)?;
        }
    }
    let played = playing.elapsed();
    let counts = stats::read();
    let presses = keys.len() as u64 * u64::from(repeat);
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
    let mut out = format!(
        "seed {seed}: {} keys × {repeat} = {presses} presses\n",
        keys.len()
    );
    out.push_str(&format!("load and check  {:10.2} ms\n", ms(loaded)));
    out.push_str(&format!("new game        {:10.2} ms\n", ms(started)));
    out.push_str(&format!(
        "play            {:10.2} ms  ({:.3} ms a press)\n",
        ms(played),
        ms(played) / presses.max(1) as f64
    ));
    let g = &s.r.w.s.game;
    out.push_str(&format!("game time {}, turn {}\n", g.time, g.turn()));
    match counts {
        Some(counts) => {
            for (c, n) in counts {
                out.push_str(&format!(
                    "{:<15} {n:>12}  ({:.1} a press)\n",
                    c.name(),
                    n as f64 / presses.max(1) as f64
                ));
            }
        }
        None => out.push_str("counters: build with `--features stats`\n"),
    }
    if let Some(times) = stats::times() {
        for (sp, ns) in times {
            let t = ns as f64 / 1e6;
            out.push_str(&format!(
                "{:<15} {t:10.2} ms  ({:.0} % of play)\n",
                sp.name(),
                100.0 * t / ms(played).max(1e-9)
            ));
        }
    }
    Ok(out)
}

/// `rlml mod export` (D 3.6): plans the export in memory, then writes the
/// files, the main file's include line and moves the mod to the archive.
fn mod_export(files: &DiskFiles, main: &str, name: &str, dry_run: bool) -> ExitCode {
    let e = match rlml_core::devmod::export(files, main, name) {
        Ok(e) => e,
        Err(errors) => {
            for line in errors {
                eprintln!("{line}");
            }
            eprintln!("nothing was written");
            return ExitCode::FAILURE;
        }
    };
    let verb = if dry_run { "would write" } else { "wrote" };
    let root = &files.game;
    let write = |path: &str, text: &str| -> std::io::Result<()> {
        let p = root.join(path);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(p, text)
    };
    let done = || -> std::io::Result<()> {
        for (path, text) in &e.files {
            if !dry_run {
                write(path, text)?;
            }
            println!("{verb} {path}");
        }
        if !dry_run {
            write(&e.main.0, &e.main.1)?;
        }
        println!("{verb} {}: {}", e.main.0, e.include);
        let (from, to) = &e.archive;
        if !dry_run {
            if let Some(dir) = root.join(to).parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::rename(root.join(from), root.join(to))?;
        }
        let moved = if dry_run { "would move" } else { "moved" };
        println!("{moved} {from}/ to {to}/");
        Ok(())
    };
    match done() {
        Ok(()) => {
            if !dry_run {
                println!("the game loads the mod as its own; the definitions are the same");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

/// `rlml mod merge` (D 3.6): plans the merge in memory, shows its diff
/// and writes it when the user says so.
fn mod_merge(files: &DiskFiles, main: &str, name: &str, dry_run: bool, yes: bool) -> ExitCode {
    use std::io::{BufRead, IsTerminal, Write};
    let m = match rlml_core::devmod::merge(files, main, name) {
        Ok(m) => m,
        Err(errors) => {
            for line in errors {
                eprintln!("{line}");
            }
            eprintln!("nothing was written");
            return ExitCode::FAILURE;
        }
    };
    for (path, old, new) in &m.changed {
        print!("{}", rlml_core::devmod::unified(path, old, new, 3));
    }
    if !m.residual.is_empty() {
        println!("\nexported to mods/{name}/ rather than merged:");
        for r in &m.residual {
            println!("  {r}");
        }
    }
    let (from, to) = &m.archive;
    println!("\n{from}/ goes to {to}/; the definitions are the same as with the mod");
    if dry_run {
        return ExitCode::SUCCESS;
    }
    if !yes {
        if !std::io::stdin().is_terminal() {
            eprintln!("nothing was written: --yes writes without asking");
            return ExitCode::FAILURE;
        }
        print!("write these changes? [y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim(), "y" | "Y" | "yes" | "k" | "K" | "kyllä") {
            println!("nothing was written");
            return ExitCode::SUCCESS;
        }
    }
    let root = &files.game;
    let done = || -> std::io::Result<()> {
        for (path, _, text) in &m.changed {
            let p = root.join(path);
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(p, text)?;
        }
        if let Some(dir) = root.join(to).parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::rename(root.join(from), root.join(to))
    };
    match done() {
        Ok(()) => {
            println!("wrote {} files and moved {from}/ to {to}/", m.changed.len());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

/// One generated map, or with `samples` the figures of many
/// (RLML-generointi.md step 6).
fn generate(
    model: &rlml_core::model::Model,
    map: &str,
    seed: u64,
    set: &[(String, rlml_core::rt::value::Value)],
    show: Option<&str>,
    samples: u32,
) -> Result<String, String> {
    use rlml_core::rt::generate::{GenStats, preview};
    use std::fmt::Write;
    let fails_line = |s: &GenStats| {
        s.fails
            .iter()
            .map(|(l, n)| format!("line {l}: {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if samples == 0 {
        let p = match preview(model, map, seed, set, show) {
            Ok(p) => p,
            Err(rlml_core::rt::generate::GenFailure { message, stats }) => {
                let mut out = format!("{message}\n");
                if let Some(s) = stats {
                    let _ = writeln!(out, "{} attempts; rejected: {}", s.tried, fails_line(&s));
                }
                return Err(out);
            }
        };
        let s = &p.stats;
        let mut out = String::new();
        let how = match (&s.fell_back, s.chosen) {
            (Some(f), Some((k, sc))) => {
                format!("{f}: attempt {} of {}, score {sc}", k + 1, s.tried)
            }
            (Some(f), None) => format!("{f} after {} attempts", s.tried),
            (None, Some((k, sc))) => {
                format!("attempt {} of {} accepted, score {sc}", k + 1, s.tried)
            }
            (None, None) => "drawn".to_string(),
        };
        let _ = writeln!(out, "{map}: generator {}, seed {seed}, {how}", s.generator);
        if !s.fails.is_empty() {
            let _ = writeln!(out, "rejected: {}", fails_line(s));
        }
        for row in &p.map {
            let _ = writeln!(out, "{row}");
        }
        if let (Some(name), Some(rows)) = (show, &p.shown) {
            let _ = writeln!(out, "\n{name}:");
            for row in rows {
                let _ = writeln!(out, "{row}");
            }
        }
        return Ok(out);
    }
    let mut attempts: Vec<u32> = vec![];
    let mut fails: std::collections::BTreeMap<usize, u32> = Default::default();
    let mut how: std::collections::BTreeMap<String, u32> = Default::default();
    let mut scores: Vec<i64> = vec![];
    let mut generator = String::new();
    for k in 0..samples as u64 {
        let stats = match preview(model, map, seed + k, set, None) {
            Ok(p) => p.stats,
            Err(f) => match f.stats {
                Some(s) => *s,
                None => return Err(format!("{}\n", f.message)),
            },
        };
        generator = stats.generator.clone();
        attempts.push(stats.tried);
        for (l, n) in &stats.fails {
            *fails.entry(*l).or_default() += n;
        }
        let key = stats.fell_back.clone().unwrap_or_else(|| "accepted".into());
        *how.entry(key).or_default() += 1;
        if let Some((_, sc)) = stats.chosen {
            scores.push(sc);
        }
    }
    let total: u32 = attempts.iter().sum();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{map}: generator {generator}, {samples} samples from seed {seed}"
    );
    let _ = writeln!(
        out,
        "attempts: {total} in all, {:.1} a map, at most {}",
        total as f64 / samples as f64,
        attempts.iter().max().copied().unwrap_or(0)
    );
    let _ = writeln!(
        out,
        "chosen: {}",
        how.iter()
            .map(|(h, n)| format!("{h} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (l, n) in &fails {
        let _ = writeln!(
            out,
            "rejected at line {l}: {n}/{total} attempts ({:.1} %)",
            *n as f64 * 100.0 / total.max(1) as f64
        );
    }
    if !scores.is_empty() {
        scores.sort();
        let _ = writeln!(
            out,
            "score: min {}, median {}, max {}",
            scores[0],
            scores[scores.len() / 2],
            scores[scores.len() - 1]
        );
    }
    Ok(out)
}

/// A seed for a new game: the clock and the process mixed (M 5.1).
fn random_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut s = nanos ^ ((std::process::id() as u64) << 32);
    // a seed fits a page's 32 bits too, so the same game plays in both
    rlml_core::rt::rng::splitmix64(&mut s) >> 32
}
