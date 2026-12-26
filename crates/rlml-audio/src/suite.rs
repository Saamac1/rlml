//! Reactive music (RLML-reagoiva-musiikki, D 12.12): a `suite` is a song
//! made of parts, each a list of short MIDI files like a tracker's order
//! list. The game chooses a part, and the change waits for a beat, a bar
//! or the end of the file that plays.
//!
//! Here is what the engine plays next and when; [`crate::engine`] renders
//! it, one file on each of its players in turn, so that a file's last notes
//! ring out under the next one.

use crate::RATE;
use crate::layers::Begins;
use std::sync::Arc;

/// Where a change of music happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Now,
    Beat,
    Bar,
    /// The end of the MIDI file that plays.
    End,
}

impl At {
    pub fn from_word(w: &str) -> Option<At> {
        Some(match w {
            "now" => At::Now,
            "beat" => At::Beat,
            "bar" => At::Bar,
            "end" => At::End,
            _ => return None,
        })
    }
}

/// `suite NAME …`: its parts and how one goes to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Suite {
    pub name: String,
    pub parts: Vec<Part>,
    pub moves: Vec<Move>,
}

/// `- part NAME "FILE"… [loop | then PART]`.
#[derive(Clone, Debug)]
pub struct Part {
    /// The part's song in the bank (`SONG.CAVE.FIGHT`).
    pub song: usize,
    pub files: Vec<Arc<midisidious::Song>>,
    /// Each file's layers.
    pub layers: Vec<crate::layers::Layers>,
    pub looped: bool,
    pub then: Option<usize>,
}

impl PartialEq for Part {
    fn eq(&self, o: &Part) -> bool {
        self.song == o.song
            && self.looped == o.looped
            && self.then == o.then
            && self.layers == o.layers
            && self.files.len() == o.files.len()
            && self
                .files
                .iter()
                .zip(&o.files)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

impl Part {
    /// It plays once and gives the music back to the game's state.
    pub fn once(&self) -> bool {
        !self.looped && self.then.is_none()
    }
}

/// `- PART to PART [via PART | fill PART] [at WHERE]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub via: Option<usize>,
    /// A part that plays over the old one up to the change.
    pub fill: Option<usize>,
    pub at: Option<At>,
}

/// A song's milliseconds in samples.
pub(crate) fn samples(ms: f64) -> u64 {
    (ms * RATE as f64 / 1000.0).round().max(0.0) as u64
}

/// The samples before a file's first whole bar: its pickup.
pub(crate) fn lead(s: &midisidious::Song) -> u64 {
    s.beats.first().map_or(0, |b| samples(b.ms))
}

/// The bar line where the file ends.
pub(crate) fn end(s: &midisidious::Song) -> u64 {
    samples(s.bars_end)
}

/// The first place at or after sample `now` of the file.
pub(crate) fn place(s: &midisidious::Song, now: u64, at: At) -> u64 {
    let end = end(s).max(now);
    match at {
        At::Now => now,
        At::End => end,
        At::Beat | At::Bar => {
            let k = s.beats.partition_point(|b| samples(b.ms) < now);
            s.beats[k..]
                .iter()
                .find(|b| b.bar || at == At::Beat)
                .map_or(end, |b| samples(b.ms))
        }
    }
}

/// Does a beat begin at this sample, and with it a bar or a phrase of
/// `phrase` bars?
pub(crate) fn beat_at(s: &midisidious::Song, at: u64, phrase: u8) -> Option<Begins> {
    let k = s.beats.partition_point(|b| samples(b.ms) < at);
    let b = s.beats.get(k)?;
    let bars = || s.beats[..k].iter().filter(|b| b.bar).count();
    (samples(b.ms) == at).then(|| match b.bar {
        true if bars() % phrase.max(1) as usize == 0 => Begins::Phrase,
        true => Begins::Bar,
        false => Begins::Beat,
    })
}

/// Where a fill begins over a file for a change at `at`, and the sample of
/// the fill there: on the first beat from `now` on from which the rest of
/// the fill ends at the change. `None` when no beat is left.
pub(crate) fn fill_from(
    s: &midisidious::Song,
    fill: &midisidious::Song,
    now: u64,
    at: u64,
) -> Option<(u64, u64)> {
    let all = end(fill);
    let k = s.beats.partition_point(|b| samples(b.ms) < now);
    s.beats[k..]
        .iter()
        .map(|b| samples(b.ms))
        .take_while(|b| *b < at)
        // the tempo's rounding may leave the last bar a hair longer
        .find(|b| at - b <= all + 64)
        .map(|b| (b, all.saturating_sub(at - b)))
}

/// A fill that waits for its beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fill {
    pub part: usize,
    /// The sample of the file that plays where it begins, and its own.
    pub at: u64,
    pub from: u64,
    /// The sample of the file that plays where it ends.
    pub until: u64,
}

/// A change that waits.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Want {
    part: usize,
    via: Option<usize>,
    /// Until it begins.
    fill: Option<Fill>,
    /// The sample of the file that plays.
    at: u64,
}

/// What a suite plays now and goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seq {
    pub suite: usize,
    pub part: usize,
    pub file: usize,
    /// The part after this one, which is a `via`.
    goal: Option<usize>,
    want: Option<Want>,
}

/// What comes after the file that plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Next {
    File(Seq),
    /// The part played once and is over.
    Over,
}

impl Seq {
    pub fn new(suite: usize, part: usize) -> Seq {
        Seq {
            suite,
            part,
            file: 0,
            goal: None,
            want: None,
        }
    }

    pub fn song<'a>(&self, s: &'a Suite) -> &'a Arc<midisidious::Song> {
        let files = &s.parts[self.part].files;
        &files[self.file.min(files.len() - 1)]
    }

    pub fn layers(&self, s: &Suite) -> crate::layers::Layers {
        let p = &s.parts[self.part];
        p.layers[self.file.min(p.layers.len() - 1)]
    }

    /// Asks for a part while sample `now` of the file plays. The part it
    /// already goes to changes nothing, and the one that plays calls off a
    /// change that waits.
    pub fn ask(&mut self, s: &Suite, part: usize, now: u64, at: Option<At>) {
        let coming = self.goal.or(s.parts[self.part].then);
        if part == self.goal.unwrap_or(self.part) || coming == Some(part) {
            self.want = None;
            return;
        }
        if self.want.is_some_and(|w| w.part == part) && at.is_none() {
            return;
        }
        let rule = s.moves.iter().find(|m| m.from == self.part && m.to == part);
        let at = at.or(rule.and_then(|m| m.at)).unwrap_or(At::Bar);
        let to = place(self.song(s), now, at);
        // a change that comes at once has no time for a fill
        let fill = rule.and_then(|m| m.fill);
        let fill = fill.filter(|_| matches!(at, At::Bar | At::End));
        let fill = fill.and_then(|part| {
            let (at, from) = fill_from(self.song(s), &s.parts[part].files[0], now, to)?;
            Some(Fill {
                part,
                at,
                from,
                until: to,
            })
        });
        self.want = Some(Want {
            part,
            via: rule.and_then(|m| m.via),
            fill,
            at: to,
        });
    }

    /// Does a change wait?
    pub fn waits(&self) -> bool {
        self.want.is_some()
    }

    /// The fill that waits for its beat.
    pub fn fill(&self) -> Option<Fill> {
        self.want?.fill
    }

    /// The fill has begun, or is not to.
    pub fn no_fill(&mut self) {
        if let Some(w) = &mut self.want {
            w.fill = None;
        }
    }

    /// What plays next, and the sample of this file where it takes over.
    pub fn next(&self, s: &Suite) -> (u64, Next) {
        if let Some(w) = self.want {
            let mut n = Seq::new(self.suite, w.via.unwrap_or(w.part));
            n.goal = w.via.map(|_| w.part);
            return (w.at, Next::File(n));
        }
        let p = &s.parts[self.part];
        let end = end(self.song(s));
        let to = |part| Next::File(Seq::new(self.suite, part));
        let next = if self.file + 1 < p.files.len() {
            Next::File(Seq {
                file: self.file + 1,
                ..*self
            })
        } else if let Some(g) = self.goal {
            to(g)
        } else if let Some(t) = p.then {
            to(t)
        } else if p.looped {
            to(self.part)
        } else {
            Next::Over
        };
        (end, next)
    }

    /// The same place in another bank's suite, by the parts' numbers there;
    /// what is gone there is not gone to.
    pub fn moved(
        &self,
        suite: usize,
        part: usize,
        s: &Suite,
        find: impl Fn(usize) -> Option<usize>,
    ) -> Seq {
        Seq {
            suite,
            part,
            file: self.file.min(s.parts[part].files.len() - 1),
            goal: self.goal.and_then(&find),
            want: self.want.and_then(|w| {
                Some(Want {
                    part: find(w.part)?,
                    via: w.via.and_then(&find),
                    fill: w
                        .fill
                        .and_then(|f| find(f.part).map(|part| Fill { part, ..f })),
                    at: w.at,
                })
            }),
        }
    }
}
