//! The game as one file (`bundle.sh`): `{ "main": "game.rlml", "game":
//! {path: text}, "engine": {path: text} }`, the game's paths from its
//! folder and the engine's from the repository (`lib/std.rlml`), as the
//! disk loader finds them.

use rlml_core::load::MemFiles;
use rlml_core::model::Model;

/// The bundle's files as the loader reads them.
pub fn files(
    game: impl IntoIterator<Item = (String, String)>,
    engine: impl IntoIterator<Item = (String, String)>,
) -> MemFiles {
    MemFiles {
        game: game.into_iter().collect(),
        engine: engine.into_iter().collect(),
        // the browser plays the game as published: no overrides/ (D 3.2)
        user: Default::default(),
    }
}

/// The checked game, or its load and check errors one a line.
pub fn load(files: &MemFiles, main: &str) -> Result<Model, String> {
    let (m, report) = rlml_core::check_game(files, main);
    if report.has_errors() {
        return Err(report
            .errors()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("\n"));
    }
    Ok(m)
}

/// The bundle's sound files (`"blobs": {path: base64}`): MIDI songs, their
/// `.himmeli.cfg` and samples, by their paths from the game's folder.
pub type Blobs = std::collections::BTreeMap<String, Vec<u8>>;

/// Standard base64 (RFC 4648, with or without `=`).
pub fn base64(text: &str) -> Result<Vec<u8>, String> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in text.as_bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        let v = value(c).ok_or("not base64")?;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

/// A path without `.` and `..` steps, with `/` between its names.
fn clean(p: &std::path::Path) -> String {
    let mut names: Vec<String> = vec![];
    for c in p.components() {
        match c {
            std::path::Component::Normal(n) => names.push(n.to_string_lossy().into_owned()),
            std::path::Component::ParentDir => {
                names.pop();
            }
            _ => {}
        }
    }
    names.join("/")
}

/// The circuit's bank from the bundle (D 12), as the terminal reads it
/// from the disk: the model's files in load order, and the sound files
/// from `blobs`. The game's files sit under `game/` and the engine's
/// under `engine/`, so a path from `/` starts at the game's folder.
pub fn sound(m: &Model, files: &MemFiles, blobs: Blobs) -> Result<rlml_audio::bank::Bank, String> {
    use rlml_core::load::{Files, Root};
    let list: Vec<_> = m
        .files
        .iter()
        .filter_map(|p| {
            let top = match p.root {
                Root::Game => "game",
                Root::Engine => "engine",
                Root::User => "user",
            };
            let src = files.read(p.root, &p.path)?;
            let path = std::path::Path::new(top).join(&p.path);
            let dir = path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
            Some(rlml_app::circuit::game_file(p.display(), src, dir))
        })
        .collect();
    let read = rlml_app::circuit::read_game_from(
        &list,
        std::path::Path::new("game"),
        Some(Box::new(move |path| {
            let p = clean(path);
            p.strip_prefix("game/")
                .and_then(|p| blobs.get(p))
                .cloned()
                .ok_or_else(|| "not in the game's bundle".to_string())
        })),
    );
    let (errors, _) = rlml_app::circuit::notes(&read);
    match errors.into_iter().next() {
        Some(e) => Err(e),
        None => Ok(read.bank),
    }
}
