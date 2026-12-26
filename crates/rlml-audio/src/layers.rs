//! Layers (D 12.12): tracks of a song that are heard only from some tension
//! on. They play all the time, so one comes in where the song is.
//!
//! The tension the music feels rises at the next beat and falls at a bar
//! line, once two whole bars have been calmer, so that the music does not
//! flutter when the tension goes back and forth over a limit.

/// The tension (percent) from which each MIDI channel is heard, 0 always.
pub type Layers = [u8; 16];

/// Whole calm bars before a layer goes.
pub const CALM_BARS: usize = 2;
/// A layer comes in this fast (seconds): its notes start on the beat.
pub(crate) const RISE: f32 = 0.008;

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

    /// A beat of the music begins, or with `bar` a bar.
    pub fn beat(&mut self, bar: bool) {
        self.felt = self.felt.max(self.bar);
        if bar {
            self.bars.rotate_right(1);
            self.bars[0] = self.bar;
            self.bar = self.now;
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

    #[test]
    fn it_rises_on_a_beat_and_falls_after_two_calm_bars() {
        let mut t = Tension::default();
        t.settle();
        t.beat(true);
        t.set(60.0);
        assert!(!t.hears(50));
        t.beat(false);
        assert!(t.hears(50) && t.hears(60) && !t.hears(61));
        t.set(0.0);
        // the rest of this bar and two whole ones
        for _ in 0..2 {
            t.beat(false);
            t.beat(true);
            assert!(t.hears(50));
        }
        t.beat(false);
        assert!(t.hears(50));
        t.beat(true);
        assert_eq!(t.felt(), 0.0);
        // a peak between two beats is felt too
        t.set(80.0);
        t.set(10.0);
        t.beat(false);
        assert!(t.hears(80));
    }

    #[test]
    fn back_and_forth_over_a_limit_keeps_the_layer() {
        let mut t = Tension::default();
        t.settle();
        for k in 0..40 {
            t.set(if k % 8 == 0 { 40.0 } else { 20.0 });
            t.beat(k % 4 == 0);
            assert!(t.hears(40), "beat {k}");
        }
    }
}
