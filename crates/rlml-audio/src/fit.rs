//! `- fit SONG [except "TRACK"…]` (D 12.12): a stinger that takes its notes from the harmony
//! of the music it plays over. A stinger may start on any beat, and no note
//! of its own suits every chord.
//!
//! The versions are made when the game loads, one for each beat of each
//! file, so that the audio thread only picks one.

use crate::suite::{lead, samples};
use midisidious::{Event, Song, ev, wave};
use std::sync::Arc;

/// A stinger's versions over a song or a suite.
#[derive(Debug)]
pub struct Fit {
    /// Each file, and the version for each of its beats.
    files: Vec<(Arc<Song>, Vec<Arc<Song>>)>,
}

/// A note is in the harmony when it sounds this much of what the most
/// sounding one does.
const HEARD: f64 = 0.5;
/// A note that sounds when the stinger's does counts this many times one
/// that comes after it, such as a passing note.
const TOGETHER: f64 = 2.5;

/// Notes closer than this (ms) on a channel are a run.
const RUN: f64 = 150.0;

type Note = (f64, f64, usize, Option<usize>);

/// Where each note of a song begins and ends (ms), and its indices in the
/// events. Drums have no pitch to fit, nor do the tracks in `except`.
fn notes(s: &Song, except: &[String]) -> Vec<Note> {
    let left = s.tracks.iter().filter(|t| except.contains(&t.name));
    let left = left.fold(0u16, |a, t| a | t.channels);
    let on = |e: &Event| {
        let ch = (e.ch & 15) as usize;
        e.kind == ev::ON && s.inst[ch].wave != wave::DRUMS && left >> ch & 1 == 0
    };
    let mut out = vec![];
    for (i, e) in s.events.iter().enumerate().filter(|(_, e)| on(e)) {
        let off = (i + 1..s.events.len()).find(|&k| {
            let o = &s.events[k];
            o.kind == ev::OFF && (o.ch, o.a) == (e.ch, e.a)
        });
        let end = off.map_or(s.length_ms, |k| s.events[k].ms);
        out.push((e.ms as f64, end as f64, i, off));
    }
    out
}

/// The pitch classes heard from `from` to `to` (ms). The upper voices count
/// more than the bass: a stinger clashes with the melody, while a bass goes
/// on under other chords.
fn harmony(s: &Song, except: &[String], from: f64, to: f64) -> [bool; 12] {
    let mut heard = [0.0f64; 12];
    for (a, b, i, _) in notes(s, except) {
        let long = b.min(to) - a.max(from);
        if long > 0.0 {
            let note = s.events[i].a;
            let height = ((note as f64 - 40.0) / 30.0).clamp(0.1, 1.5);
            let first = if a < from + 30.0 { TOGETHER } else { 1.0 };
            heard[note as usize % 12] += long * height * first;
        }
    }
    let most = heard.iter().fold(0.0f64, |a, b| a.max(*b));
    heard.map(|h| most > 0.0 && h >= most * HEARD)
}

/// The nearest note in the harmony, the lower of two.
fn nearest(note: u8, chord: &[bool; 12]) -> u8 {
    let near = [0i32, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5, -6];
    near.iter()
        .map(|d| note as i32 + d)
        .find(|n| (0..=127).contains(n) && chord[*n as usize % 12])
        .map_or(note, |n| n as u8)
}

impl Fit {
    /// `files`: the music's files, each with the one that follows it.
    /// `except`: tracks without a pitch, in the stinger and in the music.
    pub fn new(sting: &Arc<Song>, except: &[String], files: &[(Arc<Song>, Arc<Song>)]) -> Fit {
        let start = sting.beats.first().map_or(0.0, |b| b.ms);
        let mut mine = notes(sting, except);
        // a quick run only passes by: its last note is the one that stays
        let runs = |x: &Note, y: &Note| {
            sting.events[x.2].ch == sting.events[y.2].ch && (20.0..RUN).contains(&(y.0 - x.0))
        };
        let all = mine.clone();
        mine.retain(|x| !all.iter().any(|y| runs(x, y)));
        let version = |f: &Song, next: &Song, beat: f64| {
            let mut s = (**sting).clone();
            let long = 60_000.0 / f.tempo.max(20.0) as f64;
            for (a, _, i, off) in &mine {
                let at = (beat + a - start).max(0.0);
                let chord = if at < f.bars_end - 1.0 {
                    harmony(f, except, at, at + long)
                } else {
                    let first = next.beats.first().map_or(0.0, |b| b.ms);
                    let at = at - f.bars_end + first;
                    harmony(next, except, at, at + long)
                };
                let n = nearest(s.events[*i].a, &chord);
                s.events[*i].a = n;
                if let Some(k) = off {
                    s.events[*k].a = n;
                }
            }
            Arc::new(s)
        };
        let files = files.iter().map(|(f, next)| {
            let all = f.beats.iter().map(|b| version(f, next, b.ms)).collect();
            (f.clone(), all)
        });
        Fit {
            files: files.collect(),
        }
    }

    /// The version that starts at sample `now` of the file.
    pub(crate) fn at(&self, file: &Arc<Song>, sting: &Song, now: u64) -> Option<&Arc<Song>> {
        let (f, all) = self.files.iter().find(|(f, _)| Arc::ptr_eq(f, file))?;
        let at = now + lead(sting) + 64;
        let k = f.beats.partition_point(|b| samples(b.ms) <= at);
        all.get(k.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_note_of_a_chord() {
        // C and E
        let mut c = [false; 12];
        (c[0], c[4]) = (true, true);
        assert_eq!(nearest(66, &c), 64);
        assert_eq!(nearest(60, &c), 60);
        assert_eq!(nearest(62, &c), 60, "the lower of two");
        assert_eq!(nearest(71, &c), 72);
        assert_eq!(nearest(66, &[false; 12]), 66);
    }
}
