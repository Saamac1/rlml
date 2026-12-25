//! The game as a front end drives it (M 7, M 8): keys, pointer, pads,
//! time and window size come in, frames go out. No terminal, threads or
//! clock of its own, so the terminal (`rlml-tui`), the window
//! (`rlml-sdl`) and the browser (`rlml-web`) share it.

pub mod app;
#[cfg(feature = "audio")]
pub mod circuit;
pub mod cursor;
pub mod debug;
#[cfg(feature = "desktop")]
pub mod desktop;
pub mod draw;
pub mod events;
pub mod input;
pub mod join;
pub mod menu;
pub mod pad;
pub mod panel;
pub mod sound;
