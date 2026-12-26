//! Layers (D 12.12): tracks of a song that are heard only from some tension
//! on. They play all the time, so one comes in where the song is.
//!
//! The tension the music feels rises at the next beat. It falls between two
//! phrases, once two whole bars have been calmer: a layer plays its phrase
//! to the end, and does not flutter when the tension goes back and forth
//! over a limit. A phrase is four bars (`- phrase N`) from the start of a file,
//! or what is left of it.

/// The tension (percent) from which each MIDI channel is heard, 0 always.
pub type Layers = [u8; 16];

/// Whole calm bars before a layer goes.
pub const CALM_BARS: usize = 2;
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
) -> Result<Layers, (&'a str, &'a str, usize)> {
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
