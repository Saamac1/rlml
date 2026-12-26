//! What the game's side asks of a circuit, whether it plays on a device
//! (`out::Device`, through a queue to the audio thread) or is rendered
//! by the caller (`Local`, the browser's worker).

use crate::bank::{Bank, Role};
use crate::engine::{Change, Engine, Handle, OWN_HANDLES};
use crate::sample::Pcm;
use crate::suite::At;
use crate::voice::Play;
use std::sync::Arc;

pub trait Circuit {
    /// Plays `sfx` (M 9.3 `play`); the handle is the game's at once.
    fn play(&mut self, sfx: usize, args: Play, delay: u32) -> Handle;
    fn stop(&mut self, h: Handle, fade: u32);
    fn set_room(&mut self, room: Option<usize>, fade: u32);
    fn set_ambience(&mut self, sfx: Option<usize>, fade: u32);
    fn change_music(&mut self, change: Change);
    /// The game's tension, 0..100, for the music's layers (D 12.12).
    fn set_tension(&mut self, percent: f32);
    fn set_music_sound(&mut self, sfx: Option<usize>, fade: u32);
    fn stinger(&mut self, song: usize, at: Option<At>);
    fn set_volume(&mut self, role: Option<Role>, volume: f32);
    /// Plays `bank` from the next sound on (M 5.7).
    fn swap_bank(&mut self, bank: Bank);
    fn steer(&mut self, h: Handle, gain: f32, pan: f32, far: bool);
    /// `bus_volume(bus, to, fade)`: `fade` in seconds.
    fn set_bus_volume(&mut self, bus: usize, to: f32, fade: f32);
    /// Speaks a rendered line (RLML-aanipiiri 7); `stop` with the handle
    /// cuts it. The caller keeps `pcm` until the line has ended.
    fn speak(&mut self, pcm: Arc<Pcm>, bus: usize, gain: f32) -> Handle;
    /// Frames played so far, for timing lines.
    fn clock(&self) -> u64;
}

/// A circuit the caller renders (`render`), as the browser's worker does
/// for its audio worklet.
///
/// A page may not sound before the player has pressed or clicked
/// something, so the circuit starts deaf: until `live`, the one-off
/// sounds and stingers are dropped, as they would all play at once when
/// the sound starts, while the room, the ambience and the music are kept
/// and start with it.
pub struct Local {
    pub engine: Engine,
    next: u32,
    pub live: bool,
}

impl Local {
    pub fn new(bank: Bank, seed: u64) -> Local {
        Local {
            engine: Engine::new(bank, seed),
            next: 0,
            live: false,
        }
    }

    /// Renders interleaved stereo frames; the circuit is live from now.
    pub fn render(&mut self, out: &mut [f32]) {
        self.live = true;
        self.engine.render(out);
    }
}

impl Circuit for Local {
    fn play(&mut self, sfx: usize, args: Play, delay: u32) -> Handle {
        self.next = self.next.wrapping_add(1) & !OWN_HANDLES;
        let handle = Handle(self.next | OWN_HANDLES);
        // a continuous sound is steered and stopped later, so it plays
        // even before the sound starts
        let looped = self.engine.bank().sfx.get(sfx).is_some_and(|d| d.looped);
        if self.live || looped {
            self.engine.play_as(sfx, args, delay, Some(handle));
        }
        handle
    }

    fn stop(&mut self, h: Handle, fade: u32) {
        self.engine.stop(h, fade);
    }

    fn set_room(&mut self, room: Option<usize>, fade: u32) {
        self.engine.set_room(room, fade);
    }

    fn set_ambience(&mut self, sfx: Option<usize>, fade: u32) {
        self.engine.set_ambience(sfx, fade);
    }

    fn change_music(&mut self, change: Change) {
        self.engine.change_music(change);
    }

    fn set_tension(&mut self, percent: f32) {
        self.engine.set_tension(percent);
    }

    fn set_music_sound(&mut self, sfx: Option<usize>, fade: u32) {
        self.engine.set_music_sound(sfx, fade);
    }

    fn stinger(&mut self, song: usize, at: Option<At>) {
        if self.live {
            self.engine.stinger(song, at);
        }
    }

    fn set_volume(&mut self, role: Option<Role>, volume: f32) {
        self.engine.set_volume(role, volume);
    }

    fn swap_bank(&mut self, bank: Bank) {
        let last = vec![None; bank.sfx.len()];
        // the old bank is freed here: there is no audio thread to spare
        drop(self.engine.swap_bank(Box::new(bank), last));
    }

    fn steer(&mut self, h: Handle, gain: f32, pan: f32, far: bool) {
        self.engine.steer(h, gain, pan, far);
    }

    fn set_bus_volume(&mut self, bus: usize, to: f32, fade: f32) {
        self.engine.set_bus_volume(bus, to, fade);
    }

    fn speak(&mut self, pcm: Arc<Pcm>, bus: usize, gain: f32) -> Handle {
        self.next = self.next.wrapping_add(1) & !OWN_HANDLES;
        let handle = Handle(self.next | OWN_HANDLES);
        // a line before the sound starts would speak late: it is dropped
        if self.live {
            self.engine.speak_as(pcm, bus, gain, Some(handle));
        }
        handle
    }

    fn clock(&self) -> u64 {
        self.engine.clock()
    }
}

/// A circuit shared with the one who renders it: the game sends to it,
/// and the worker renders it, on the same thread.
impl<C: Circuit> Circuit for std::rc::Rc<std::cell::RefCell<C>> {
    fn play(&mut self, sfx: usize, args: Play, delay: u32) -> Handle {
        self.borrow_mut().play(sfx, args, delay)
    }
    fn stop(&mut self, h: Handle, fade: u32) {
        self.borrow_mut().stop(h, fade)
    }
    fn set_room(&mut self, room: Option<usize>, fade: u32) {
        self.borrow_mut().set_room(room, fade)
    }
    fn set_ambience(&mut self, sfx: Option<usize>, fade: u32) {
        self.borrow_mut().set_ambience(sfx, fade)
    }
    fn change_music(&mut self, change: Change) {
        self.borrow_mut().change_music(change)
    }
    fn set_tension(&mut self, percent: f32) {
        self.borrow_mut().set_tension(percent)
    }
    fn set_music_sound(&mut self, sfx: Option<usize>, fade: u32) {
        self.borrow_mut().set_music_sound(sfx, fade)
    }
    fn stinger(&mut self, song: usize, at: Option<At>) {
        self.borrow_mut().stinger(song, at)
    }
    fn set_volume(&mut self, role: Option<Role>, volume: f32) {
        self.borrow_mut().set_volume(role, volume)
    }
    fn swap_bank(&mut self, bank: Bank) {
        self.borrow_mut().swap_bank(bank)
    }
    fn steer(&mut self, h: Handle, gain: f32, pan: f32, far: bool) {
        self.borrow_mut().steer(h, gain, pan, far)
    }
    fn set_bus_volume(&mut self, bus: usize, to: f32, fade: f32) {
        self.borrow_mut().set_bus_volume(bus, to, fade)
    }
    fn speak(&mut self, pcm: Arc<Pcm>, bus: usize, gain: f32) -> Handle {
        self.borrow_mut().speak(pcm, bus, gain)
    }
    fn clock(&self) -> u64 {
        self.borrow().clock()
    }
}
