//! Singing in a `midi` song (RLML-laulu, D 12.9): kuiskaaja sings the
//! file's lyrics to their melody while midisidious plays the rest.
//!
//! The singing is rendered phrase by phrase off the audio thread, like the
//! lines of [`crate::speech`], into a [`Pcm`] whose first sample is the
//! song's start. The song's player reads it at the song's own position, so
//! a loop, a fade or a start in the middle keeps the two together. What is
//! not rendered yet is silent: the singing joins where the song is then.

use crate::RATE;
use crate::bank::VoiceDef;
use crate::sample::{Pcm, Writer};
use kuiskaaja::{Prosody, Singer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The singing beside the instruments: kuiskaaja's samples in midisidious's
/// scale, where a song's sum is around ±10.
/// kuiskaaja brings every phrase to the same loudness, so it fits all voices.
const LEVEL: f32 = 2.4;

/// The fade-in where the singing starts in the middle of a sound.
const RISE: f32 = 1.0 / (RATE as f32 * 0.003);

/// The fade-out of what was sung when a loop jumps back.
const RING: f32 = 1.0 / (RATE as f32 * 0.1);

/// One song's singing, shared by the banks and players that hold the song.
pub struct Singing {
    singer: Singer,
    voice: kuiskaaja::Voice,
    gain: f32,
    pcm: Arc<Pcm>,
    /// Frames until the last note has surely ended.
    length: u64,
    asked: AtomicBool,
    work: Mutex<Work>,
}

/// What is rendered so far.
struct Work {
    out: Option<Writer<Arc<Pcm>>>,
    /// The next phrase, and when each starts, in frames.
    next: usize,
    starts: Vec<i64>,
    /// Samples a later phrase may still add to, from frame `from` on.
    open: Vec<f32>,
    from: i64,
}

impl std::fmt::Debug for Singing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Singing({:?}, {:?})", self.singer.name, self.pcm)
    }
}

impl Singing {
    pub fn new(singer: Singer, voice: &VoiceDef, gain: f32) -> Singing {
        let pcm = Arc::new(Pcm::empty(RATE, 1));
        let end = singer
            .notes
            .iter()
            .map(|n| n.start + n.dur)
            .fold(0.0, f32::max);
        let starts = singer
            .phrase_starts()
            .iter()
            .map(|s| (s * RATE as f32) as i64)
            .collect();
        Singing {
            length: ((end + singer.delay_ms / 1000.0 + 1.0) * RATE as f32) as u64,
            voice: voice.voice,
            gain: gain * voice.gain * LEVEL,
            asked: AtomicBool::new(false),
            work: Mutex::new(Work {
                out: Some(Writer::new(pcm.clone())),
                next: 0,
                starts,
                open: vec![],
                from: 0,
            }),
            pcm,
            singer,
        }
    }

    /// Asks for the singing before it is played: a thread of its own
    /// renders it. Where there are no threads, [`Singing::advance`] does.
    pub fn prepare(self: &Arc<Self>) {
        if self.asked.swap(true, Ordering::Relaxed) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let s = self.clone();
            let made = std::thread::Builder::new()
                .name("rlml-singing".into())
                .spawn(move || while s.advance() {});
            // no thread now: a later play asks again
            if made.is_err() {
                self.asked.store(false, Ordering::Relaxed);
            }
        }
    }

    /// Has [`Singing::prepare`] been called?
    pub fn asked(&self) -> bool {
        self.asked.load(Ordering::Relaxed)
    }

    pub fn ready(&self) -> bool {
        self.pcm.done()
    }

    /// Renders all that is left, for `rlml audio` and tests.
    pub fn finish(&self) {
        while self.advance() {}
    }

    /// Renders the next phrase; `false` when all is rendered. Never on the
    /// audio thread.
    pub fn advance(&self) -> bool {
        let Ok(mut w) = self.work.lock() else {
            return false;
        };
        let w = &mut *w;
        let Some(out) = &mut w.out else { return false };
        let mut full = false;
        if w.next < w.starts.len() {
            let (at, x) = self
                .singer
                .render_phrase(w.next, &self.voice, Prosody::NEUTRAL, RATE);
            w.next += 1;
            let end = (at + x.len() as i64 - w.from).max(0) as usize;
            if end > w.open.len() {
                w.open.resize(end, 0.0);
            }
            for (i, y) in x.iter().enumerate() {
                if let Ok(k) = usize::try_from(at + i as i64 - w.from) {
                    w.open[k] += y;
                }
            }
            // no later phrase adds before the next one's start
            let sure = match w.starts.get(w.next) {
                Some(s) => (s - w.from).max(0) as usize,
                None => w.open.len(),
            };
            if sure > w.open.len() {
                w.open.resize(sure, 0.0);
            }
            full = out.push(&w.open[..sure]).is_err();
            w.open.drain(..sure);
            w.from += sure as i64;
        }
        if full || w.next >= w.starts.len() {
            if let Some(out) = w.out.take() {
                out.finish();
            }
            w.open = vec![];
            return false;
        }
        true
    }
}

/// A player's place in its song's singing.
#[derive(Default)]
pub struct Voice {
    singing: Option<Arc<Singing>>,
    /// The frame that follows the last one read.
    next: u64,
    /// The fade-in after a start, a jump or a gap in the rendering.
    level: f32,
    /// What still rings from before a loop's jump, and its gain.
    ring: u64,
    ring_level: f32,
}

impl Voice {
    pub fn start(&mut self, singing: Option<Arc<Singing>>, at: u64) {
        *self = Voice {
            singing,
            next: at,
            ..Voice::default()
        };
    }

    /// Does the song still need to run for the singing at frame `at`?
    pub fn sings(&self, at: u64) -> bool {
        self.singing
            .as_ref()
            .is_some_and(|s| at < s.length && (!s.pcm.done() || at < s.pcm.frames() as u64))
    }

    /// The singing at the song's frame `at`, in midisidious's scale.
    #[inline]
    pub fn sample(&mut self, at: u64) -> f32 {
        let Some(s) = &self.singing else { return 0.0 };
        if at != self.next {
            self.ring = self.next;
            self.ring_level = self.level;
            self.level = 0.0;
        }
        self.next = at + 1;
        let mut x = 0.0;
        if at < s.pcm.frames() as u64 {
            self.level = (self.level + RISE).min(1.0);
            x = s.pcm.get(at as usize, 0) * self.level;
        } else {
            self.level = 0.0;
        }
        if self.ring_level > 0.0 {
            x += s.pcm.get(self.ring as usize, 0) * self.ring_level;
            self.ring += 1;
            self.ring_level -= RING;
        }
        x * s.gain
    }
}
