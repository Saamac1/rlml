//! The game's sound on the audio device (M 7.6): the circuit's bank read
//! from the game's files, and the app's cues played on it by name.

use rlml_app::sound::Cue;
use rlml_audio::bank::Bank;
use rlml_audio::engine::Engine;
use rlml_audio::out::Device;
use rlml_audio::parse::{GameFile, Note, Read};
use rlml_audio::voice::Play;

pub use rlml_app::sound::SoundOut;
pub use rlml_audio::parse::read_game;

/// The circuit's bank and the device that plays it.
/// Reads the bank from a model's files, or tells of the first error.
pub type BankReader = Box<dyn FnMut(&rlml_core::model::Model) -> Result<Bank, String>>;

pub struct DeviceSound {
    bank: Bank,
    device: Device,
    reader: Option<BankReader>,
    /// The continuous sounds playing, by the app's handle.
    sources: Vec<(u64, rlml_audio::engine::Handle)>,
    /// The game's `play` handles and the device's, newest last; the oldest
    /// go when there are many, as their sounds have long ended.
    handles: std::collections::VecDeque<(u64, rlml_audio::engine::Handle)>,
}

/// `play` handles kept for `stop`.
const HANDLES: usize = 512;

impl DeviceSound {
    /// Opens the default output and plays `bank` on it.
    pub fn open(bank: Bank, seed: u64) -> Result<DeviceSound, String> {
        let device = Device::open(Engine::new(bank.clone(), seed))?;
        Ok(DeviceSound {
            bank,
            device,
            reader: None,
            sources: vec![],
            handles: std::collections::VecDeque::new(),
        })
    }

    /// How `f5` reads the sounds again (M 5.7).
    pub fn with_reader(mut self, reader: BankReader) -> DeviceSound {
        self.reader = Some(reader);
        self
    }

    /// The device's name, for the player.
    pub fn name(&self) -> &str {
        &self.device.name
    }
}

/// Fades in samples at 44.1 kHz.
fn samples(seconds: f32) -> u32 {
    (seconds.max(0.0) * rlml_audio::RATE as f32) as u32
}

impl SoundOut for DeviceSound {
    fn reload(&mut self, m: &rlml_core::model::Model) -> Result<(), String> {
        let Some(read) = self.reader.as_mut() else {
            return Ok(());
        };
        let bank = read(m)?;
        self.device.swap_bank(bank.clone());
        self.bank = bank;
        // the old handles name the old bank's sounds, which play out
        Ok(())
    }

    fn cue(&mut self, cue: Cue) {
        match cue {
            Cue::Play {
                sound,
                gain,
                pan,
                pitch,
                handle,
                far,
            } => {
                // a name the circuit does not know stays silent; `check`
                // has told of it
                if let Some(i) = self.bank.find(&sound) {
                    let args = Play {
                        gain,
                        pan,
                        pitch,
                        far,
                        ..Play::default()
                    };
                    let h = self.device.play(i, args, 0);
                    if let Some(game) = handle {
                        // a continuous sound's handle stays until it stops
                        if game & rlml_app::sound::SOURCE_HANDLE != 0 {
                            self.sources.push((game, h));
                            return;
                        }
                        if self.handles.len() >= HANDLES {
                            self.handles.pop_front();
                        }
                        self.handles.push_back((game, h));
                    }
                }
            }
            Cue::Steer {
                handle,
                gain,
                pan,
                far,
            } => {
                if let Some((_, h)) = self.sources.iter().find(|(g, _)| *g == handle) {
                    self.device.steer(*h, gain, pan, far);
                }
            }
            Cue::Stop { handle, fade } if handle & rlml_app::sound::SOURCE_HANDLE != 0 => {
                if let Some(k) = self.sources.iter().position(|(g, _)| *g == handle) {
                    let (_, h) = self.sources.swap_remove(k);
                    self.device.stop(h, samples(fade));
                }
            }
            Cue::Stop { handle, fade } => {
                if let Some(k) = self.handles.iter().position(|(g, _)| *g == handle) {
                    let (_, h) = self.handles.remove(k).unwrap();
                    self.device.stop(h, samples(fade));
                }
            }
            Cue::Room(name, fade) => {
                let room = name.and_then(|n| self.bank.find_room(&n));
                self.device.set_room(room, samples(fade));
            }
            Cue::Ambience(name, fade) => {
                let sfx = name.and_then(|n| self.bank.find(&n));
                self.device.set_ambience(sfx, samples(fade));
            }
            // a song, or a sound (`audio … loop`) as the music
            Cue::Music(name, fade, from) => {
                let song = name.as_ref().and_then(|n| self.bank.find_song(n));
                let sound = name.as_ref().and_then(|n| self.bank.find(n));
                match (song, sound) {
                    (None, Some(s)) => self.device.set_music_sound(Some(s), samples(fade)),
                    _ => {
                        self.device
                            .set_music(song, samples(fade), (from.max(0.0) * 1000.0) as u32)
                    }
                }
            }
            Cue::Stinger(name) => {
                if let Some(i) = self.bank.find_song(&name) {
                    self.device.stinger(i);
                }
            }
            Cue::BusVolume { bus, to, fade } => self.device.set_bus_volume(bus, to, fade),
        }
    }
}

/// A read's errors and warnings as `FILE:LINE: …` lines.
pub fn notes(read: &Read) -> (Vec<String>, Vec<String>) {
    let line = |kind: &str, n: &Note| match (n.file.as_str(), n.line) {
        ("", _) => format!("{kind}: {}", n.text),
        (f, 0) => format!("{f}: {kind}: {}", n.text),
        (f, l) => format!("{f}:{l}: {kind}: {}", n.text),
    };
    (
        read.errors.iter().map(|n| line("error", n)).collect(),
        read.warnings.iter().map(|n| line("warning", n)).collect(),
    )
}

/// A file of the game for the circuit's reader.
pub fn game_file(name: String, src: String, dir: std::path::PathBuf) -> GameFile {
    let markdown = name.ends_with(".md");
    GameFile {
        name,
        src,
        dir,
        markdown,
    }
}
