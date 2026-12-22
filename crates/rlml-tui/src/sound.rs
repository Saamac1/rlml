//! The game's sound on the audio device (M 7.6): the circuit's bank read
//! from the game's files, and the app's cues played on it by name
//! (`rlml_app::circuit`).

use rlml_audio::bank::Bank;
use rlml_audio::engine::Engine;
use rlml_audio::out::Device;

pub use rlml_app::circuit::{BankReader, game_file, notes, read_game};
pub use rlml_app::sound::SoundOut;

/// The cues on the audio device.
pub type DeviceSound = rlml_app::circuit::CircuitSound<Device>;

/// Opens the default output and plays `bank` on it.
pub fn open(bank: Bank, seed: u64) -> Result<DeviceSound, String> {
    let device = Device::open(Engine::new(bank.clone(), seed))?;
    Ok(DeviceSound::new(bank, device))
}
