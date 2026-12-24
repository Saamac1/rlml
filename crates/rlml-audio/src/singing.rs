//! Singing in a `midi` song (RLML-laulu, D 12.9): kuiskaaja sings the
//! file's lyrics to their melody while midisidious plays the rest. Each
//! track with lyrics is a singer, so a file can hold a choir.
//!
//! The singing is rendered phrase by phrase off the audio thread, like the
//! lines of [`crate::speech`], into a [`Pcm`] whose first sample is the
//! song's start. The song's player reads it at the song's own position, so
//! a loop, a fade or a start in the middle keeps the two together. What is
//! not rendered yet is silent: the singing joins where the song is then.
//!
//! The singing can also be a sound file (`sing from "CHOIR.ogg"`), which
//! is decoded the same way in the singers' place.

use crate::RATE;
use crate::bank::VoiceDef;
use crate::engine::MUSIC_LEVEL;
use crate::sample::{Decoding, Pcm, Writer, hermite, open_bytes};
use kuiskaaja::{Prosody, Singer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The singing beside the instruments: kuiskaaja's samples in midisidious's
/// scale, where a song's sum is around ±10.
/// kuiskaaja brings every phrase to the same loudness, so it fits all voices.
const LEVEL: f32 = 2.4;

/// Packets of a file decoded in one [`Singing::advance`].
const PACKETS: usize = 50;

/// The fade-in where the singing starts in the middle of a sound.
const RISE: f32 = 1.0 / (RATE as f32 * 0.003);

/// The fade-out of what was sung when a loop jumps back.
const RING: f32 = 1.0 / (RATE as f32 * 0.1);

/// The gains of left and right: in the middle full on both.
fn sides(gain: f32, pan: f32) -> [f32; 2] {
    let pan = pan.clamp(-1.0, 1.0);
    [gain * (1.0 - pan).sqrt(), gain * (1.0 + pan).sqrt()]
}

/// One singer of a song.
pub struct Part {
    singer: Singer,
    voice: kuiskaaja::Voice,
    /// Left and right; a singer in the middle is at full on both.
    gain: [f32; 2],
}

impl Part {
    pub fn new(singer: Singer, voice: &VoiceDef, gain: f32, pan: f32) -> Part {
        Part {
            singer,
            voice: voice.voice,
            gain: sides(gain * voice.gain * LEVEL, pan),
        }
    }
}

/// One song's singing, shared by the banks and players that hold the song.
pub struct Singing {
    /// None when a file sings.
    parts: Vec<Part>,
    /// Left and right of the samples: a file's; the parts have theirs.
    gain: [f32; 2],
    /// Frames of `pcm` in one of the circuit's.
    step: f64,
    /// One channel, or two when someone stands aside.
    pcm: Arc<Pcm>,
    /// Frames until the last note has surely ended.
    length: u64,
    asked: AtomicBool,
    work: Mutex<Work>,
}

/// What is rendered so far.
struct Work {
    out: Option<Writer<Arc<Pcm>>>,
    /// All the singers' phrases, by the frame each starts at: the part and
    /// its phrase. `next` is the next one to render.
    phrases: Vec<(i64, usize, usize)>,
    next: usize,
    /// Samples a later phrase may still add to, from frame `from` on.
    open: Vec<f32>,
    from: i64,
    file: Option<Decoding<Arc<Pcm>>>,
}

impl std::fmt::Debug for Singing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let names: Vec<&str> = self.parts.iter().map(|p| &*p.singer.name).collect();
        write!(f, "Singing({names:?}, {:?})", self.pcm)
    }
}

impl Singing {
    pub fn new(parts: Vec<Part>) -> Singing {
        let wide = parts.iter().any(|p| p.gain[0] != p.gain[1]);
        let pcm = Arc::new(Pcm::empty(RATE, 1 + wide as usize));
        let mut phrases = vec![];
        let mut end = 0.0f32;
        for (i, p) in parts.iter().enumerate() {
            let starts = p.singer.phrase_starts();
            phrases.extend(
                starts
                    .iter()
                    .enumerate()
                    .map(|(k, s)| ((s * RATE as f32) as i64, i, k)),
            );
            for n in &p.singer.notes {
                end = end.max(n.start + n.dur + p.singer.delay_ms / 1000.0);
            }
        }
        phrases.sort();
        Singing {
            length: ((end + 1.0) * RATE as f32) as u64,
            asked: AtomicBool::new(false),
            work: Mutex::new(Work {
                out: Some(Writer::new(pcm.clone())),
                phrases,
                next: 0,
                open: vec![],
                from: 0,
                file: None,
            }),
            pcm,
            parts,
            gain: [1.0; 2],
            step: 1.0,
        }
    }

    /// Singing from a sound file's bytes (OGG, WAV or MP3), whose start is
    /// the song's. It is as loud as the file is as an `audio` sound.
    pub fn from_file(data: Vec<u8>, gain: f32, pan: f32) -> Result<Singing, String> {
        let (file, pcm, frames) = open_bytes(data)?;
        let step = pcm.rate as f64 / RATE as f64;
        Ok(Singing {
            // unknown until it is decoded
            length: frames.map_or(u64::MAX, |f| (f as f64 / step) as u64 + 1),
            asked: AtomicBool::new(false),
            work: Mutex::new(Work {
                out: None,
                phrases: vec![],
                next: 0,
                open: vec![],
                from: 0,
                file: Some(file),
            }),
            pcm,
            parts: vec![],
            gain: sides(gain / MUSIC_LEVEL, pan),
            step,
        })
    }

    /// All the singing as the file that would replace it: its channels and
    /// samples at the circuit's rate. `None` if it is a file already.
    pub fn samples(&self) -> Option<(usize, Vec<f32>)> {
        if self.parts.is_empty() {
            return None;
        }
        self.finish();
        let ch = self.pcm.channels;
        let all = (0..self.pcm.frames())
            .flat_map(|i| (0..ch).map(move |c| self.pcm.get(i, c) * MUSIC_LEVEL))
            .collect();
        Some((ch, all))
    }

    /// The samples at the song's frame `at`, `None` when they are not
    /// there (yet).
    #[inline]
    fn at(&self, at: u64) -> Option<[f32; 2]> {
        if self.step == 1.0 {
            return (at < self.pcm.frames() as u64)
                .then(|| [0, 1].map(|c| self.pcm.get(at as usize, c) * self.gain[c]));
        }
        let x = at as f64 * self.step;
        let i = x as usize;
        let t = (x - i as f64) as f32;
        (i < self.pcm.frames()).then(|| {
            [0, 1].map(|c| {
                let p = |k| self.pcm.get(k, c);
                hermite(p(i.saturating_sub(1)), p(i), p(i + 1), p(i + 2), t) * self.gain[c]
            })
        })
    }

    pub fn channels(&self) -> usize {
        self.pcm.channels
    }

    /// How many sing.
    pub fn singers(&self) -> usize {
        self.parts.len()
    }

    /// Asks for the singing before it is played: a thread of its own
    /// renders it. Where there are no threads (the browser), whoever sees
    /// that it is [`Singing::asked`] renders it elsewhere and
    /// [`Singing::feed`]s it here, or calls [`Singing::advance`].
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

    /// What is rendered from frame `from` on, interleaved, for another
    /// copy of the song to be fed.
    pub fn rendered(&self, from: usize) -> Vec<f32> {
        (from..self.pcm.frames())
            .flat_map(|i| (0..self.pcm.channels).map(move |c| self.pcm.get(i, c)))
            .collect()
    }

    /// Takes the next samples as another copy of the song
    /// [`Singing::rendered`] them; `done` with the last. After the first
    /// this copy renders nothing itself.
    pub fn feed(&self, values: &[f32], done: bool) {
        let Ok(mut w) = self.work.lock() else { return };
        if self.pcm.done() {
            return;
        }
        w.file = None;
        w.next = w.phrases.len();
        let out = w.out.get_or_insert_with(|| Writer::new(self.pcm.clone()));
        let full = out.push(values).is_err();
        if (done || full)
            && let Some(out) = w.out.take()
        {
            out.finish();
        }
    }

    /// Renders the next phrase; `false` when all is rendered. Never on the
    /// audio thread.
    pub fn advance(&self) -> bool {
        let Ok(mut w) = self.work.lock() else {
            return false;
        };
        let w = &mut *w;
        if let Some(file) = &mut w.file {
            // about a second at a time
            for _ in 0..PACKETS {
                match file.step() {
                    Ok(true) => {}
                    end => {
                        if let Err(e) = end {
                            let _ = self.pcm.error.set(e);
                        }
                        if let Some(f) = w.file.take() {
                            f.finish();
                        }
                        return false;
                    }
                }
            }
            return true;
        }
        let Some(out) = &mut w.out else { return false };
        let mut full = false;
        let ch = self.pcm.channels;
        if let Some(&(_, part, phrase)) = w.phrases.get(w.next) {
            let p = &self.parts[part];
            let (at, x) = p
                .singer
                .render_phrase(phrase, &p.voice, Prosody::NEUTRAL, RATE);
            w.next += 1;
            let end = (at + x.len() as i64 - w.from).max(0) as usize * ch;
            if end > w.open.len() {
                w.open.resize(end, 0.0);
            }
            for (i, y) in x.iter().enumerate() {
                if let Ok(k) = usize::try_from(at + i as i64 - w.from) {
                    for (o, g) in w.open[k * ch..][..ch].iter_mut().zip(p.gain) {
                        *o += y * g;
                    }
                }
            }
            // no later phrase adds before the next one's start
            let sure = match w.phrases.get(w.next) {
                Some(&(s, ..)) => (s - w.from).max(0) as usize * ch,
                None => w.open.len(),
            };
            if sure > w.open.len() {
                w.open.resize(sure, 0.0);
            }
            full = out.push(&w.open[..sure]).is_err();
            w.open.drain(..sure);
            w.from += (sure / ch) as i64;
        }
        if full || w.next >= w.phrases.len() {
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
        self.singing.as_ref().is_some_and(|s| {
            at < s.length
                && if s.pcm.done() {
                    (at as f64 * s.step) < s.pcm.frames() as f64
                } else {
                    s.asked()
                }
        })
    }

    /// The singing at the song's frame `at`, in midisidious's scale.
    #[inline]
    pub fn sample(&mut self, at: u64) -> [f32; 2] {
        let Some(s) = &self.singing else {
            return [0.0; 2];
        };
        if at != self.next {
            self.ring = self.next;
            self.ring_level = self.level;
            self.level = 0.0;
        }
        self.next = at + 1;
        let mut x = [0.0; 2];
        if let Some(now) = s.at(at) {
            self.level = (self.level + RISE).min(1.0);
            x = now.map(|x| x * self.level);
        } else {
            self.level = 0.0;
        }
        if self.ring_level > 0.0 {
            if let Some(was) = s.at(self.ring) {
                x[0] += was[0] * self.ring_level;
                x[1] += was[1] * self.ring_level;
            }
            self.ring += 1;
            self.ring_level -= RING;
        }
        x
    }
}
