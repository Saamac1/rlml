//! Speech (RLML-aanipiiri 7): a line rendered whole by kuiskaaja at the
//! circuit's rate, and the engine's slot that plays it on its voice's bus.
//!
//! Rendering takes tens of milliseconds a line, so the game's side does it
//! off the audio thread (on a thread of its own, or in the browser in a
//! worker of its own)
//! and sends the samples to the circuit. One line speaks at a time: a new
//! one fades the one before out.

use crate::RATE;
use crate::bank::VoiceDef;
use crate::sample::Pcm;
use std::sync::Arc;

/// The fade that cuts a line: a new line, or the player's confirm
/// (RLML-aanipiiri 7).
pub const CUT_FADE: u32 = RATE * 80 / 1000;

/// The fade-in of a line, against a click.
const FADE_IN: u32 = RATE * 3 / 1000;

/// Renders `text` in `voice` at the circuit's rate, mono. A text with
/// nothing to say gives no samples.
pub fn render(text: &str, voice: &VoiceDef) -> Vec<f32> {
    kuiskaaja::render(&speakable(text), &voice.voice, RATE)
}

/// [`render`] as a sound the circuit plays.
pub fn render_pcm(text: &str, voice: &VoiceDef) -> Option<Arc<Pcm>> {
    pcm(&render(text, voice))
}

/// A line's samples as a sound; `None` if it has nothing to say.
pub fn pcm(samples: &[f32]) -> Option<Arc<Pcm>> {
    (!samples.is_empty()).then(|| Arc::new(Pcm::from_samples(RATE, 1, samples)))
}

/// The text as kuiskaaja reads it: the markup of a styled text (`{…}`)
/// goes, and so does what kuiskaaja would take for its own (`[…]`).
pub fn speakable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// A line playing in the engine.
#[derive(Default)]
pub struct Speaking {
    pub pcm: Option<Arc<Pcm>>,
    pub handle: u32,
    pub bus: usize,
    gain: f32,
    pos: usize,
    fade_left: u32,
    fade_len: u32,
}

impl Speaking {
    pub fn start(&mut self, pcm: Arc<Pcm>, bus: usize, gain: f32, handle: u32) {
        *self = Speaking {
            pcm: Some(pcm),
            handle,
            bus,
            gain,
            pos: 0,
            fade_left: 0,
            fade_len: 0,
        };
    }

    pub fn active(&self) -> bool {
        self.pcm.is_some()
    }

    pub fn fading(&self) -> bool {
        self.fade_len > 0
    }

    pub fn stop(&mut self, fade: u32) {
        if self.pcm.is_some() && (!self.fading() || fade < self.fade_left) {
            self.fade_len = fade.max(1);
            self.fade_left = self.fade_len;
        }
    }

    /// Adds the line, centred, into `bus`. When it has ended it lets its
    /// samples go: the game's side keeps them too, so the audio thread
    /// frees nothing.
    pub fn render(&mut self, bus: &mut [[f32; 2]]) {
        let Some(pcm) = &self.pcm else { return };
        let frames = pcm.frames();
        for o in bus.iter_mut() {
            if self.pos >= frames {
                break;
            }
            let mut g = self.gain;
            if self.pos < FADE_IN as usize {
                g *= self.pos as f32 / FADE_IN as f32;
            }
            if self.fade_len > 0 {
                if self.fade_left == 0 {
                    self.pos = frames;
                    break;
                }
                g *= self.fade_left as f32 / self.fade_len as f32;
                self.fade_left -= 1;
            }
            let x = pcm.get(self.pos, 0) * g;
            o[0] += x;
            o[1] += x;
            self.pos += 1;
        }
        if self.pos >= frames {
            self.pcm = None;
            self.fade_len = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_not_read() {
        assert_eq!(speakable("{c=GOLD}Kulta{/c} [nauru] on!"), "Kulta  on!");
    }

    #[test]
    fn a_line_renders_and_plays_out() {
        let v = VoiceDef {
            name: "V".into(),
            voice: kuiskaaja::VOICES[0],
            bus: None,
            gain: 1.0,
        };
        let pcm = render_pcm("Hei!", &v).unwrap();
        let n = pcm.frames();
        assert!(n > RATE as usize / 10, "{n}");
        let mut s = Speaking::default();
        s.start(pcm, 0, 1.0, 1);
        let mut bus = vec![[0.0f32; 2]; n + 10];
        s.render(&mut bus);
        assert!(!s.active());
        assert!(bus.iter().any(|x| x[0].abs() > 0.05));
        assert_eq!(bus[3][0], bus[3][1]);
        assert!(render_pcm("{}", &v).is_none());
    }

    #[test]
    fn a_cut_fades_out() {
        let v = VoiceDef {
            name: "V".into(),
            voice: kuiskaaja::VOICES[0],
            bus: None,
            gain: 1.0,
        };
        let pcm = render_pcm("Tämä on pitkä repliikki.", &v).unwrap();
        let mut s = Speaking::default();
        s.start(pcm, 0, 1.0, 1);
        let mut bus = vec![[0.0f32; 2]; 4410];
        s.render(&mut bus);
        s.stop(CUT_FADE);
        let mut bus = vec![[0.0f32; 2]; CUT_FADE as usize + 10];
        s.render(&mut bus);
        assert!(!s.active());
        assert!(bus[CUT_FADE as usize..].iter().all(|x| x[0] == 0.0));
    }
}
