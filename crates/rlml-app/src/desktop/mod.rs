//! What the front ends on a computer share (feature `desktop`): saves in
//! a folder, the audio device and the pads' reader. The terminal
//! (`rlml-tui`) and the window (`rlml-sdl`) use them; the browser has its
//! own.

pub mod pad;
pub mod saves;
pub mod sound;
#[cfg(all(feature = "xinput", target_os = "macos"))]
mod xinput;

use std::path::Path;

use rlml_core::rt::world::RtResult;

use crate::app::App;

/// The game's data folder `dir` (D 3.2): saves in `saves/`, and the
/// profile. The game that waits to begin starts again with the profile.
pub fn set_data(app: &mut App<'_>, dir: &Path) -> RtResult<()> {
    app.set_store(Box::new(saves::DiskStore::new(&dir.join("saves"))));
    // the first game started before the profile was there
    app.set_profile_store(Box::new(saves::DiskStore::plain(dir)), true)
}

/// Writes the last game's input log (M 4.4) to `path`. What fails is told
/// on the error output: it does not undo the game played.
pub fn write_log(app: &App<'_>, path: &Path) {
    let written = app
        .r
        .input_log()
        .write()
        .and_then(|t| std::fs::write(path, t).map_err(|e| format!("{}: {e}", path.display())));
    if let Err(e) = written {
        eprintln!("the input log was not written: {e}");
    }
}
