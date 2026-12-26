//! The audio device (RLML-aanipiiri, luku 9): the circuit runs in the
//! device's callback, and the game sends it commands through a queue.
//!
//! Commands are small values with indices. A new bank goes through the
//! queue boxed, and what it replaces comes back through a second queue,
//! to be freed on the game's thread: the audio thread frees nothing. The
//! callback
//! reads the queue at its start, renders and writes back counts the game
//! may read. It never allocates, locks or prints.

use crate::bank::{Bank, Role};
use crate::engine::{Change, Engine, Handle, OWN_HANDLES, Swapped};
use crate::suite::At;
use crate::voice::Play;
use crate::{CONTROL, RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Commands the queue holds between two callbacks.
const QUEUE: usize = 1024;
/// The most frames one callback renders at a time; a longer callback
/// renders in pieces.
const PIECE: usize = 4096;

/// What the game asks of the circuit.
pub enum Command {
    Play {
        sfx: usize,
        args: Play,
        delay: u32,
        handle: Handle,
    },
    Stop(Handle, u32),
    Room(Option<usize>, u32),
    Ambience(Option<usize>, u32),
    /// The music: the song, its fade in samples and where it starts (ms).
    Music(Change),
    Tension(f32),
    Stinger(usize, Option<At>),
    /// Music that is a sound, and its fade.
    MusicSound(Option<usize>, u32),
    Volume(Option<Role>, f32),
    Tempo(Option<f32>),
    /// `bus_volume`: the bus, its level and the fade in seconds.
    BusVolume(usize, f32, f32),
    /// A continuous sound's gain, pan and farness (M 7.6).
    Steer(Handle, f32, f32, bool),
    /// A bank read again (M 5.7), with its `gap` clock.
    Bank(Box<Bank>, Vec<Option<u64>>),
    /// A rendered line on a bus, with its gain (RLML-aanipiiri 7).
    Speak(Arc<crate::sample::Pcm>, usize, f32, Handle),
}

/// Counts the callback keeps for the game.
#[derive(Debug, Default)]
pub struct Status {
    /// Voices playing at the end of the last callback.
    pub active: AtomicUsize,
    /// Frames played.
    pub frames: AtomicU64,
    /// Commands dropped because the queue was full.
    pub dropped: AtomicU64,
    /// Errors the device reported (it reports them on its own thread,
    /// where they cannot be shown).
    pub errors: AtomicU64,
}

/// An open device playing the circuit.
pub struct Device {
    _stream: cpal::Stream,
    commands: rtrb::Producer<Command>,
    /// What the callback is done with, to be freed here.
    returned: rtrb::Consumer<Swapped>,
    next: u32,
    status: Arc<Status>,
    /// The device's name, for the player.
    pub name: String,
}

impl Device {
    /// Opens the default output at 44.1 kHz and starts playing `engine`.
    pub fn open(mut engine: Engine) -> Result<Device, String> {
        let host = cpal::default_host();
        let dev = host
            .default_output_device()
            .ok_or("no audio output device")?;
        let name = dev.name().unwrap_or_else(|_| "audio device".into());
        // the circuit runs at 44.1 kHz, and the device is opened at it
        let range = dev
            .supported_output_configs()
            .map_err(|e| format!("{name}: {e}"))?
            .filter(|c| {
                c.sample_format() == cpal::SampleFormat::F32
                    && c.min_sample_rate().0 <= RATE
                    && RATE <= c.max_sample_rate().0
            })
            .min_by_key(|c| (c.channels() as i32 - 2).abs())
            .ok_or_else(|| format!("{name} does not play 44.1 kHz"))?;
        let config: cpal::StreamConfig = range.with_sample_rate(cpal::SampleRate(RATE)).config();
        let channels = config.channels as usize;
        let (producer, mut consumer) = rtrb::RingBuffer::<Command>::new(QUEUE);
        let (mut give_back, returned) = rtrb::RingBuffer::<Swapped>::new(8);
        let status = Arc::new(Status::default());
        let st = status.clone();
        let mut scratch = vec![0.0f32; PIECE * 2];
        let stream = dev
            .build_output_stream(
                &config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    flush_denormals();
                    while let Ok(c) = consumer.pop() {
                        if let Some(gone) = apply(&mut engine, c)
                            && let Err(rtrb::PushError::Full(gone)) = give_back.push(gone)
                        {
                            // a full queue would free here: it leaks instead
                            std::mem::forget(gone);
                        }
                    }
                    let frames = data.len() / channels;
                    let mut done = 0;
                    while done < frames {
                        // whole control blocks where it can
                        let n = (frames - done).min(PIECE);
                        let n = if n >= CONTROL { n - n % CONTROL } else { n };
                        let piece = &mut scratch[..n * 2];
                        engine.render(piece);
                        let out = &mut data[done * channels..(done + n) * channels];
                        for (o, s) in out.chunks_mut(channels).zip(piece.chunks(2)) {
                            match o.len() {
                                1 => o[0] = (s[0] + s[1]) * 0.5,
                                _ => {
                                    o[0] = s[0];
                                    o[1] = s[1];
                                    o[2..].fill(0.0);
                                }
                            }
                        }
                        done += n;
                    }
                    st.active.store(engine.active(), Ordering::Relaxed);
                    st.frames.fetch_add(frames as u64, Ordering::Relaxed);
                },
                // the device's errors come on another thread, and a
                // terminal game's screen is no place for them
                {
                    let st = status.clone();
                    move |_| {
                        st.errors.fetch_add(1, Ordering::Relaxed);
                    }
                },
                None,
            )
            .map_err(|e| format!("{name}: {e}"))?;
        stream.play().map_err(|e| format!("{name}: {e}"))?;
        Ok(Device {
            _stream: stream,
            commands: producer,
            returned,
            next: 0,
            status,
            name,
        })
    }

    fn send(&mut self, c: Command) {
        while let Ok(gone) = self.returned.pop() {
            drop(gone);
        }
        if self.commands.push(c).is_err() {
            self.status.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Plays `sfx` (M 9.3 `play`); the handle is the game's at once, and
    /// `stop` with it works even before the circuit has started the sound.
    pub fn play(&mut self, sfx: usize, args: Play, delay: u32) -> Handle {
        self.next = self.next.wrapping_add(1) & !OWN_HANDLES;
        let handle = Handle(self.next | OWN_HANDLES);
        self.send(Command::Play {
            sfx,
            args,
            delay,
            handle,
        });
        handle
    }

    pub fn stop(&mut self, h: Handle, fade: u32) {
        self.send(Command::Stop(h, fade));
    }

    pub fn set_room(&mut self, room: Option<usize>, fade: u32) {
        self.send(Command::Room(room, fade));
    }

    pub fn set_ambience(&mut self, sfx: Option<usize>, fade: u32) {
        self.send(Command::Ambience(sfx, fade));
    }

    pub fn change_music(&mut self, change: Change) {
        self.send(Command::Music(change));
    }

    pub fn set_tension(&mut self, percent: f32) {
        self.send(Command::Tension(percent));
    }

    pub fn set_music_sound(&mut self, sfx: Option<usize>, fade: u32) {
        self.send(Command::MusicSound(sfx, fade));
    }

    pub fn stinger(&mut self, song: usize, at: Option<At>) {
        self.send(Command::Stinger(song, at));
    }

    pub fn set_volume(&mut self, role: Option<Role>, volume: f32) {
        self.send(Command::Volume(role, volume));
    }

    pub fn set_tempo(&mut self, bpm: Option<f32>) {
        self.send(Command::Tempo(bpm));
    }

    /// Plays `bank` from the next sound on (M 5.7); what plays now plays
    /// out with its old bank.
    pub fn swap_bank(&mut self, bank: Bank) {
        let last = vec![None; bank.sfx.len()];
        self.send(Command::Bank(Box::new(bank), last));
    }

    /// Moves a playing sound's gain and pan (M 7.6).
    pub fn steer(&mut self, h: Handle, gain: f32, pan: f32, far: bool) {
        self.send(Command::Steer(h, gain, pan, far));
    }

    /// `bus_volume(bus, to, fade)`: `fade` in seconds.
    pub fn set_bus_volume(&mut self, bus: usize, to: f32, fade: f32) {
        self.send(Command::BusVolume(bus, to, fade));
    }

    /// Errors the device has reported.
    pub fn errors(&self) -> u64 {
        self.status.errors.load(Ordering::Relaxed)
    }

    /// Voices playing at the last callback.
    pub fn active(&self) -> usize {
        self.status.active.load(Ordering::Relaxed)
    }

    /// Frames the device has played.
    pub fn frames(&self) -> u64 {
        self.status.frames.load(Ordering::Relaxed)
    }

    /// Commands lost to a full queue.
    pub fn dropped(&self) -> u64 {
        self.status.dropped.load(Ordering::Relaxed)
    }
}

impl crate::circuit::Circuit for Device {
    fn play(&mut self, sfx: usize, args: Play, delay: u32) -> Handle {
        Device::play(self, sfx, args, delay)
    }
    fn stop(&mut self, h: Handle, fade: u32) {
        Device::stop(self, h, fade)
    }
    fn set_room(&mut self, room: Option<usize>, fade: u32) {
        Device::set_room(self, room, fade)
    }
    fn set_ambience(&mut self, sfx: Option<usize>, fade: u32) {
        Device::set_ambience(self, sfx, fade)
    }
    fn change_music(&mut self, change: Change) {
        Device::change_music(self, change)
    }
    fn set_tension(&mut self, percent: f32) {
        Device::set_tension(self, percent)
    }
    fn set_music_sound(&mut self, sfx: Option<usize>, fade: u32) {
        Device::set_music_sound(self, sfx, fade)
    }
    fn stinger(&mut self, song: usize, at: Option<At>) {
        Device::stinger(self, song, at)
    }
    fn set_volume(&mut self, role: Option<Role>, volume: f32) {
        Device::set_volume(self, role, volume)
    }
    fn swap_bank(&mut self, bank: Bank) {
        Device::swap_bank(self, bank)
    }
    fn steer(&mut self, h: Handle, gain: f32, pan: f32, far: bool) {
        Device::steer(self, h, gain, pan, far)
    }
    fn set_bus_volume(&mut self, bus: usize, to: f32, fade: f32) {
        Device::set_bus_volume(self, bus, to, fade)
    }
    fn speak(&mut self, pcm: Arc<crate::sample::Pcm>, bus: usize, gain: f32) -> Handle {
        self.next = self.next.wrapping_add(1) & !OWN_HANDLES;
        let handle = Handle(self.next | OWN_HANDLES);
        self.send(Command::Speak(pcm, bus, gain, handle));
        handle
    }
    fn clock(&self) -> u64 {
        self.frames()
    }
}

fn apply(e: &mut Engine, c: Command) -> Option<Swapped> {
    match c {
        Command::Bank(bank, last) => return Some(e.swap_bank(bank, last)),
        Command::Play {
            sfx,
            args,
            delay,
            handle,
        } => {
            e.play_as(sfx, args, delay, Some(handle));
        }
        Command::Stop(h, fade) => e.stop(h, fade),
        Command::Room(r, fade) => e.set_room(r, fade),
        Command::Ambience(a, fade) => e.set_ambience(a, fade),
        Command::Music(c) => e.change_music(c),
        Command::Tension(t) => e.set_tension(t),
        Command::Stinger(s, at) => e.stinger(s, at),
        Command::MusicSound(s, fade) => e.set_music_sound(s, fade),
        Command::Volume(r, v) => e.set_volume(r, v),
        Command::Tempo(b) => e.set_tempo(b),
        Command::BusVolume(b, to, fade) => e.set_bus_volume(b, to, fade),
        Command::Steer(h, gain, pan, far) => e.steer(h, gain, pan, far),
        Command::Speak(pcm, bus, gain, h) => {
            e.speak_as(pcm, bus, gain, Some(h));
        }
    }
    None
}

/// Denormals flush to zero on this thread (FTZ and DAZ); the feedback
/// paths also clear tiny values themselves, for other processors.
#[inline]
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    #[allow(deprecated)]
    // SAFETY: setting MXCSR's FTZ (bit 15) and DAZ (bit 6) changes only how
    // this thread rounds tiny floats.
    unsafe {
        use std::arch::x86_64::{_mm_getcsr, _mm_setcsr};
        _mm_setcsr(_mm_getcsr() | 0x8040);
    }
}
