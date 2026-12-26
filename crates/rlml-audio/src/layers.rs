//! Layers (D 12.12): tracks of a song that are heard only from some tension
//! on. They play all the time, so one comes in where the song is.
//!
//! The tension the music feels rises at the next beat. It falls between two
//! phrases, once two whole bars have been calmer: a layer plays its phrase
//! to the end, and does not flutter when the tension goes back and forth
//! over a limit. A phrase is four bars (`- phrase N`) from the start of a file,
//! or what is left of it.
//!
//! `- vary` glides with the tension instead: a channel's expression, reverb
//! and tuning, and a low-pass over the whole song.

use crate::RATE;

/// What the tension does to a song's MIDI channels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layers {
    /// The tension (percent) from which each channel is heard, 0 always.
    pub from: [u8; 16],
    pub vary: [Vary; 16],
    pub low: Option<Low>,
}

/// `- vary WHO …`: a channel's values at the tensions 0 and 100.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vary {
    pub expression: [f32; 2],
    pub reverb: [f32; 2],
    pub cents: [f32; 2],
}

impl Default for Vary {
    fn default() -> Vary {
        Vary {
            expression: [1.0; 2],
            reverb: [1.0; 2],
            cents: [0.0; 2],
        }
    }
}

/// `- vary all low A..B [q N]`: the cutoffs (Hz) at the tensions 0 and 100.
/// A steep one falls 24 dB an octave, a gentle one 12.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Low {
    pub hz: [f32; 2],
    pub q: f32,
    pub steep: bool,
}

impl Low {
    /// The filter's character comes from the song's bank: the synthetic
    /// ones sweep, the others open as a door does.
    pub fn new(hz: [f32; 2], q: Option<f32>, bank: Option<&str>) -> Low {
        let steep = matches!(bank, Some("scifi" | "chiptune"));
        let q = q.unwrap_or(if steep { 3.0 } else { FLAT });
        Low { hz, q, steep }
    }
}

const FLAT: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The value at `mood` percent.
fn at(v: [f32; 2], mood: f32) -> f32 {
    v[0] + (v[1] - v[0]) * mood / 100.0
}

/// How a song's `vary` follows the mood: on its player.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Varying {
    /// The mood it is set to; `None` until it is.
    mood: Option<f32>,
    /// The low-pass: its coefficient, and each side's two stages.
    g: f32,
    z: [[[f32; 2]; 2]; 2],
}

impl Varying {
    pub fn follow(&mut self, l: &Layers, mds: &mut midisidious::Mds, mood: f32) {
        if self.mood == Some(mood) {
            return;
        }
        self.mood = Some(mood);
        for (ch, v) in l.vary.iter().enumerate() {
            if *v != Vary::default() {
                mds.set_vary(
                    ch as u8,
                    at(v.expression, mood),
                    at(v.reverb, mood),
                    at(v.cents, mood) / 100.0,
                );
            }
        }
        if let Some(low) = l.low {
            // evenly in octaves
            let hz = low.hz[0] * (low.hz[1] / low.hz[0]).powf(mood / 100.0);
            self.g = (std::f32::consts::PI * hz / RATE as f32).tan();
        }
    }

    /// Filters a sample (left, right).
    #[inline]
    pub fn filter(&mut self, low: &Low, x: [f32; 2]) -> [f32; 2] {
        let mut out = x;
        for (y, z) in out.iter_mut().zip(&mut self.z) {
            let stages = if low.steep { 2 } else { 1 };
            for (z, q) in z.iter_mut().take(stages).zip([low.q, FLAT]) {
                let (g, r) = (self.g, 1.0 / q);
                let hp = (*y - (r + g) * z[0] - z[1]) / (1.0 + g * (g + r));
                let bp = g * hp + z[0];
                let lp = g * bp + z[1];
                *z = [g * hp + bp, g * bp + lp];
                *y = lp;
            }
        }
        out
    }

    /// Clears what is too quiet to hear, before it slows the filter down.
    pub fn flush(&mut self) {
        for z in self.z.iter_mut().flatten().flatten() {
            if z.abs() < 1e-15 {
                *z = 0.0;
            }
        }
    }
}

/// Whole calm bars before a layer goes.
pub const CALM_BARS: usize = 2;
/// The time constant of the mood's glide.
const MOOD_BEATS: f32 = 2.0;
/// Bars in a phrase, unless the song says `- phrase N`.
pub const PHRASE: u8 = 4;

/// What begins with a beat.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) enum Begins {
    Beat,
    Bar,
    Phrase,
}

/// `- layer "TRACK" from P%` as one file has it: the file's channels where
/// a track of that name plays. `Err` names two layers on one channel.
pub(crate) fn of_file<'a>(
    song: &midisidious::Song,
    layers: &'a [(String, u8)],
) -> Result<[u8; 16], (&'a str, &'a str, usize)> {
    let mut out = [0u8; 16];
    let mut by: [Option<&str>; 16] = [None; 16];
    for (name, from) in layers {
        for t in song.tracks.iter().filter(|t| t.name == *name) {
            for ch in (0..16).filter(|c| t.channels >> c & 1 != 0) {
                if let Some(other) = by[ch]
                    && out[ch] != *from
                {
                    return Err((other, name, ch + 1));
                }
                by[ch] = Some(name);
                out[ch] = *from;
            }
        }
    }
    Ok(out)
}

/// The game's tension and what the music feels of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Tension {
    now: f32,
    felt: f32,
    /// The highest of this bar so far, and of the whole bars before it.
    bar: f32,
    bars: [f32; CALM_BARS],
    /// What `vary` follows: it glides to the tension.
    mood: f32,
}

impl Tension {
    pub fn set(&mut self, t: f32) {
        self.now = t.clamp(0.0, 100.0);
        self.bar = self.bar.max(self.now);
    }

    /// The music feels the game's tension at once: it starts.
    pub fn settle(&mut self) {
        *self = Tension {
            now: self.now,
            felt: self.now,
            bar: self.now,
            bars: [0.0; CALM_BARS],
            mood: self.now,
        };
    }

    /// A beat of the music begins, and with it maybe a bar or a phrase.
    pub fn beat(&mut self, what: Begins) {
        self.felt = self.felt.max(self.bar);
        if what >= Begins::Bar {
            self.bars.rotate_right(1);
            self.bars[0] = self.bar;
            self.bar = self.now;
        }
        if what == Begins::Phrase {
            self.felt = self.bars.iter().fold(self.now, |a, b| a.max(*b));
        }
    }

    /// `n` samples pass at `bpm`: the mood glides most of the way to the
    /// tension in a bar.
    pub fn glide(&mut self, n: usize, bpm: f32) {
        let left = self.now - self.mood;
        if left.abs() < 0.05 {
            self.mood = self.now;
        } else {
            let beats = n as f32 / RATE as f32 * bpm / 60.0;
            self.mood += left * (1.0 - (-beats / MOOD_BEATS).exp());
        }
    }

    pub fn mood(&self) -> f32 {
        self.mood
    }

    pub fn felt(&self) -> f32 {
        self.felt
    }

    /// Is a channel heard from this tension on?
    pub fn hears(&self, from: u8) -> bool {
        self.felt >= from as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beat `k` of a song in 4/4.
    fn at(k: usize) -> Begins {
        match k {
            k if k % (4 * PHRASE as usize) == 0 => Begins::Phrase,
            k if k % 4 == 0 => Begins::Bar,
            _ => Begins::Beat,
        }
    }

    /// The first beat without the layer, when the tension falls just before
    /// beat `calm`.
    fn gone(calm: usize) -> usize {
        let mut t = Tension::default();
        t.set(60.0);
        t.settle();
        (0..64)
            .find(|k| {
                if *k == calm {
                    t.set(0.0);
                }
                t.beat(at(*k));
                !t.hears(50)
            })
            .unwrap()
    }

    #[test]
    fn it_rises_on_a_beat_and_falls_between_phrases() {
        let mut t = Tension::default();
        t.settle();
        t.beat(Begins::Phrase);
        t.set(60.0);
        assert!(!t.hears(50));
        t.beat(Begins::Beat);
        assert!(t.hears(50) && t.hears(60) && !t.hears(61));
        // a peak between two beats is felt too
        t.set(80.0);
        t.set(10.0);
        t.beat(Begins::Beat);
        assert!(t.hears(80));
        // bars 3 and 4 are calm: the phrase of 4 bars ends
        assert_eq!(gone(8), 16);
        // only bar 4 is: the next phrase ends
        assert_eq!(gone(9), 32);
    }

    #[test]
    fn back_and_forth_over_a_limit_keeps_the_layer() {
        let mut t = Tension::default();
        t.settle();
        for k in 0..80 {
            t.set(if k % 8 == 0 { 40.0 } else { 20.0 });
            t.beat(at(k));
            assert!(t.hears(40), "beat {k}");
        }
    }
}
