//! RLML in a terminal (M 7, M 8) on Termplate: the game itself is
//! `rlml-app`; this is the terminal. Saves, sound and pads are
//! shared with the window (`rlml_app::desktop`).

pub mod term;

pub use rlml_app::desktop::{saves, sound};
