//! RLML in a window of its own (M 7, M 8): the same cells as in the
//! terminal, drawn with a bitmap font. The game itself is `rlml-app` and
//! the font, the pixels and the window are Termplate's `termplate-sdl`;
//! this is what joins them.
//!
//! * `window` (feature `window`) plays a game: `play` as `rlml play
//!   --window` does, and `run` for a program that has its own window,
//!   font or pictures over the cells.
//! * [`picture`] draws a game without a window, for tests and
//!   screenshots.

#[cfg(feature = "window")]
pub mod window;

pub use termplate_sdl;
use termplate_sdl::{Canvas, Font};

use rlml_app::app::App;

/// The game's screen now, as large as the app's window is.
pub fn picture(app: &mut App<'_>, font: Font) -> Canvas {
    let (cols, rows) = app.size;
    let mut canvas = Canvas::new(font, cols, rows);
    app.pixels = Some((canvas.width(), canvas.height()));
    app.resize(cols, rows);
    canvas.draw(&app.draw());
    canvas
}
