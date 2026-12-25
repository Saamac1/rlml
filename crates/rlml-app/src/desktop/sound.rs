//! The game's sound on the audio device (M 7.6): the circuit's bank read
//! from the game's files, and the app's cues played on it by name
//! (`crate::circuit`).

use rlml_audio::bank::Bank;
use rlml_audio::engine::Engine;
use rlml_audio::out::Device;

pub use crate::circuit::{BankReader, game_file, notes, read_game};
pub use crate::sound::SoundOut;

/// The cues on the audio device.
pub type DeviceSound = crate::circuit::CircuitSound<Device>;

/// Opens the default output and plays `bank` on it.
pub fn open(bank: Bank, seed: u64) -> Result<DeviceSound, String> {
    let device = Device::open(Engine::new(bank.clone(), seed))?;
    Ok(DeviceSound::new(bank, device))
}
