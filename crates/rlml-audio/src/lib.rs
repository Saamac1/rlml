//! RLML's sound circuit (RLML-aanipiiri, D 12, M 7.6).
//!
//! The circuit runs at a fixed 44.1 kHz ([`RATE`]). Sound is presentation:
//! nothing here touches the game's state, and the same commands render the
//! same samples on the same platform (not across platforms).
//!
//! - [`value`]: the sound value forms (D 12.4)
//! - [`bank`] and [`parse`]: `sfx` definitions and their reader
//! - [`dsp`]: oscillators, noise, the state-variable filter, the limiter
//! - [`voice`]: one playing effect and its layers
//! - [`engine`]: the voice pool, buses and master
//! - [`wave`]: drawn waves as band-limited tables
//! - [`sample`]: WAV, OGG and MP3 sounds, decoded whole or as a stream
//! - [`speech`]: kuiskaaja's lines and the slot that speaks them
//! - [`singing`]: kuiskaaja singing a `midi` song's lyrics
//! - [`fit`]: a stinger that follows the music's harmony
//! - [`layers`]: a song's tracks that come and go with the tension
//! - [`suite`]: reactive music, a song's parts and their changes
//! - [`wav`]: WAV files in and out
//! - `out` (feature `device`): the audio device

pub mod bank;
pub mod circuit;
pub mod dsp;
pub mod engine;
pub mod fit;
pub mod layers;
#[cfg(feature = "device")]
pub mod out;
pub mod parse;
pub mod sample;
pub mod singing;
pub mod speech;
pub mod suite;
pub mod value;
pub mod voice;
pub mod wav;
pub mod wave;

/// The circuit's sample rate in Hz. The device is opened at this rate.
pub const RATE: u32 = 44_100;
/// Samples per control block: modulators (vibrato, LFOs, filter cutoff) are
/// computed once per block and interpolated within it.
pub const CONTROL: usize = 32;

pub use bank::Bank;
pub use engine::Engine;
