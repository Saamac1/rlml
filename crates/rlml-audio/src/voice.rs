//! One playing effect: its layers, each a source through drive, filter,
//! envelope, gain and pan (RLML-aanipiiri, luku 3). All state is inline,
//! so starting and rendering a voice never allocates.

use crate::bank::*;
use crate::dsp::{self, Mode, Noise, Rng, Svf};
use crate::sample::hermite;
use crate::value::midi_hz;
use crate::{CONTROL, RATE};
use std::f32::consts::{PI, SQRT_2};

/// -60 dB: an exponential fall reaches it in its time (a T60 time, as
/// synth.c's quiet effects fall), and then the layer is silent.
const FLOOR: f32 = 1e-3;
/// A stolen or replaced voice fades out in 5 ms.
pub const STEAL_FADE: u32 = RATE * 5 / 1000;
/// A layer without an envelope ends with this fade.
const HOLD_FADE: f32 = 0.005;
const FOREVER: u32 = u32::MAX;

/// A `note` layer's midisidious output is scaled so that a note at `vel
/// 100` sounds about as loud as a plain `sine` layer.
const NOTE_LEVEL: f32 = 0.7;
/// midisidious voices for one sound's `note` layers.
pub const NOTE_VOICES: usize = 24;
/// Plucked strings among them (`wave string`): each has a delay line of
/// 8 kB, and the quietest gives way.
pub const NOTE_STRINGS: usize = 8;

/// One sound's midisidious player for its `note` layers: each layer has a
/// channel of its own. The engine makes it with the voice, so a play does
/// not allocate.
#[derive(Default)]
pub struct Notes(Option<Box<midisidious::Mds>>);

impl Notes {
    pub fn new(seed: u64) -> Notes {
        Notes(Some(Box::new(
            midisidious::Mds::without_reverb(RATE as i32, seed as u32 | 1, NOTE_VOICES)
                .with_strings(NOTE_STRINGS),
        )))
    }
}

impl Clone for Notes {
    fn clone(&self) -> Notes {
        match self.0 {
            Some(_) => Notes::new(1),
            None => Notes(None),
        }
    }
}

impl std::fmt::Debug for Notes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Notes"
        } else {
            "Notes(none)"
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum NoteStage {
    #[default]
    Wait,
    On,
    Off,
}

/// A `note` layer as it plays: its note of [`Bank::notes`], its channel
/// and key, and the samples until its key goes down and up. Its sound goes
/// through the layer's chain as any source's.
#[derive(Clone, Copy, Debug, Default)]
struct NoteState {
    def: usize,
    ch: u8,
    key: u8,
    vel: u8,
    /// Draws the instrument's ranges as the key goes down.
    seed: u32,
    /// The key's own frequency: what the layer's pitch is tuned from.
    key_hz: f32,
    on_in: u32,
    hold: u32,
    stage: NoteStage,
}

impl NoteState {
    /// One sample on: the key goes down after its delay and up after its
    /// hold.
    fn step(&mut self, mds: &mut midisidious::Mds, bank: &Bank, hz: f32) {
        match self.stage {
            NoteStage::Wait if self.on_in == 0 => {
                let Some(n) = bank.notes.get(self.def) else {
                    self.stage = NoteStage::Off;
                    return;
                };
                let mut rng = Rng::new(self.seed as u64);
                let instrument = n.instrument.between(&n.to, || rng.unit());
                self.tune(mds, hz);
                mds.note_on(self.ch, &instrument, self.key, self.vel);
                self.stage = NoteStage::On;
            }
            NoteStage::Wait => self.on_in -= 1,
            NoteStage::On if self.hold == FOREVER => {}
            NoteStage::On if self.hold == 0 => self.release(mds),
            NoteStage::On => self.hold -= 1,
            NoteStage::Off => {}
        }
    }

    /// Moves the note's pitch to `hz`.
    fn tune(&self, mds: &mut midisidious::Mds, hz: f32) {
        let st = 12.0 * (hz.max(1.0) / self.key_hz).log2();
        // a key's own frequency is exact
        mds.tune(self.ch, if st.abs() < 1e-3 { 0.0 } else { st });
    }

    fn release(&mut self, mds: &mut midisidious::Mds) {
        if self.stage == NoteStage::On {
            mds.note_off(self.ch, self.key);
        }
        self.stage = NoteStage::Off;
    }
}

fn samples(sec: f32) -> u32 {
    (sec.max(0.0) * RATE as f32 + 0.5) as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Done,
    Delay,
    Attack,
    Decay,
    Hold,
    Release,
    /// A drawn curve: linear towards its value at the next control block.
    Curve,
}

/// No curve.
const NO_CURVE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Default)]
struct Envelope {
    stage: Stage,
    level: f32,
    left: u32,
    inc: f32,
    mult: f32,
    perc: bool,
    attack: u32,
    decay: u32,
    sustain: f32,
    hold: u32,
    release: u32,
    /// A drawn curve's index, its length in samples, its first and last
    /// values.
    curve: u32,
    clen: u32,
    c0: f32,
    cend: f32,
}

impl Envelope {
    fn enter(&mut self, stage: Stage) {
        self.stage = stage;
        match stage {
            Stage::Attack => {
                self.left = self.attack;
                self.inc = if self.attack > 0 {
                    (1.0 - self.level) / self.attack as f32
                } else {
                    0.0
                };
                if self.attack == 0 {
                    self.level = 1.0;
                    self.enter(Stage::Decay);
                }
            }
            Stage::Decay => {
                let target = if self.perc {
                    FLOOR
                } else {
                    self.sustain.max(FLOOR)
                };
                self.left = self.decay;
                if self.decay == 0 {
                    self.level = if self.perc { 0.0 } else { self.sustain };
                    self.enter(if self.perc { Stage::Done } else { Stage::Hold });
                } else {
                    self.mult = (target / self.level.max(FLOOR)).powf(1.0 / self.decay as f32);
                }
            }
            Stage::Hold => {
                self.left = self.hold;
                if self.hold == 0 {
                    self.enter(Stage::Release);
                }
            }
            Stage::Release => {
                self.left = self.release.max(1);
                self.mult = (FLOOR / self.level.max(FLOOR)).powf(1.0 / self.left as f32);
            }
            Stage::Curve => {
                self.level = self.c0;
                self.inc = 0.0;
                self.left = self.clen.max(1);
            }
            Stage::Done => self.level = 0.0,
            Stage::Delay => {}
        }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        let out = self.level;
        match self.stage {
            Stage::Done => return 0.0,
            Stage::Delay => {
                if self.left == 0 {
                    self.enter(if self.curve != NO_CURVE {
                        Stage::Curve
                    } else {
                        Stage::Attack
                    });
                    return self.next();
                }
                self.left -= 1;
                return 0.0;
            }
            Stage::Attack | Stage::Curve => self.level = (self.level + self.inc).max(0.0),
            Stage::Decay | Stage::Release => self.level *= self.mult,
            Stage::Hold => {
                if self.left == FOREVER {
                    return out;
                }
            }
        }
        self.left = self.left.saturating_sub(1);
        if self.left == 0 {
            match self.stage {
                Stage::Attack => {
                    self.level = 1.0;
                    self.enter(Stage::Decay);
                }
                Stage::Decay if self.perc => self.enter(Stage::Done),
                Stage::Decay => self.enter(Stage::Hold),
                Stage::Hold => self.enter(Stage::Release),
                Stage::Release => self.enter(Stage::Done),
                // a curve that does not end at 0 ends with a short fade
                Stage::Curve if self.cend > 0.0 && self.level > 0.0 => self.enter(Stage::Release),
                Stage::Curve => self.enter(Stage::Done),
                _ => {}
            }
        }
        out
    }

    fn release_now(&mut self) {
        if matches!(self.stage, Stage::Delay | Stage::Done) {
            self.enter(Stage::Done);
        } else if self.stage != Stage::Release && !self.perc {
            self.enter(Stage::Release);
        }
    }

    fn delayed(&self) -> bool {
        self.stage == Stage::Delay
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct LayerState {
    source: Option<Source>,
    hz: f32,
    phase: f32,
    wrapped: bool,
    // glide
    glide_mult: f32,
    glide_left: u32,
    glide_k: f32,
    // vibrato: rate (cycles per sample), depth in octaves, start
    vib_rate: f32,
    vib_depth: f32,
    vib_after: u32,
    vib_phase: f32,
    // in-place steps
    steps: [i8; 16],
    nsteps: u8,
    step_len: u32,
    step_at: u32,
    step: u8,
    width: f32,
    pwm_rate: f32,
    pwm_depth: f32,
    fm_index: f32,
    ring: bool,
    sync: bool,
    drive: f32,
    // filter
    mode: Option<Mode>,
    svf: Svf,
    cutoff: f32,
    q: f32,
    sweep_mult: f32,
    sweep_left: u32,
    track: f32,
    lfo_cut_rate: f32,
    lfo_cut_depth: f32,
    /// `cutoff CURVE`: the curve's index, or [`NO_CURVE`].
    cut_curve: u32,
    /// A sound file: where it reads (in the file's frames), and whether it
    /// has two channels; the right channel has its own filter and output.
    spos: f64,
    stereo: bool,
    svf_r: Svf,
    right: f32,
    env: Envelope,
    gain: f32,
    gl: f32,
    gr: f32,
    lfo_gain_rate: f32,
    lfo_gain_depth: f32,
    noise: Noise,
    rng: Rng,
    /// A `note` layer: midisidious plays it, not the rest of the layer.
    note: Option<NoteState>,
    /// A `note` without an `env`: its instrument's envelope is enough.
    own_env: bool,
    /// The layer's own send to the reverb.
    reverb: f32,
    // control block: pitch multiplier and gain at the block's two ends
    t: u32,
    pm0: f32,
    pm1: f32,
    gm0: f32,
    gm1: f32,
    out: f32,
}

impl Default for Rng {
    fn default() -> Rng {
        Rng::new(0)
    }
}

/// Per-play arguments (M 9.3 `play`).
#[derive(Clone, Copy, Debug)]
pub struct Play {
    pub gain: f32,
    /// Semitones.
    pub pitch: f32,
    /// -1..1, added to every layer's pan.
    pub pan: f32,
    /// Samples of a linear fade-in (an ambience starting, `fade:`).
    pub fade_in: u32,
    /// A far sound (M 7.6): its highs are filtered away.
    pub far: bool,
}

/// The cutoff of a far sound's low-pass (M 7.6).
pub const FAR_CUTOFF: f32 = 1200.0;

impl Default for Play {
    fn default() -> Play {
        Play {
            gain: 1.0,
            pitch: 0.0,
            fade_in: 0,
            pan: 0.0,
            far: false,
        }
    }
}

fn far_coefficient() -> f32 {
    1.0 - (-std::f32::consts::TAU * FAR_CUTOFF / crate::RATE as f32).exp()
}

#[derive(Clone, Debug, Default)]
pub struct Voice {
    pub active: bool,
    /// Started before the last bank swap: it plays with the old bank.
    pub old: bool,
    pub sfx: usize,
    pub handle: u32,
    pub priority: u8,
    pub bus: usize,
    /// When it started, in samples.
    pub born: u64,
    /// Samples until it starts (a play scheduled within a later block).
    pub wait: u32,
    /// Samples left of a stop's fade, and its length.
    fade_left: u32,
    fade_len: u32,
    /// Samples left of the fade-in.
    fade_in_left: u32,
    /// When each `events:` row plays next, in samples (set by the engine).
    pub events: [u64; MAX_EVENTS],
    gain: f32,
    looped: bool,
    /// A loop's period (its `length`); 0 holds the layers.
    period: u32,
    played: u32,
    args: Play,
    /// A far sound's two-pole low-pass, left and right.
    far: [[f32; 2]; 2],
    /// The play's gain and the balance a steer moved it to (left, right),
    /// now and at the block's end: a steer glides over one block.
    steer: [f32; 3],
    steer_to: [f32; 3],
    layers: [LayerState; MAX_LAYERS],
    nlayers: usize,
    /// The player of its `note` layers, and whether it has any.
    pub notes: Notes,
    has_notes: bool,
}

impl Voice {
    /// Is it fading out after a stop?
    pub fn fading(&self) -> bool {
        self.fade_len > 0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        index: usize,
        sfx: &Sfx,
        rng: &mut Rng,
        args: Play,
        handle: u32,
        born: u64,
        wait: u32,
        bank: &Bank,
    ) {
        self.active = true;
        self.sfx = index;
        self.handle = handle;
        self.priority = sfx.priority;
        self.bus = sfx.bus;
        self.born = born;
        self.wait = wait;
        self.fade_left = 0;
        self.fade_len = 0;
        self.fade_in_left = args.fade_in;
        self.old = false;
        self.far = [[0.0; 2]; 2];
        self.gain = sfx.gain.at(rng.unit());
        self.steer = [args.gain, 1.0, 1.0];
        self.steer_to = self.steer;
        self.looped = sfx.looped;
        self.args = args;
        // drawn only for a range: other sounds keep their random stream
        self.args.pitch += if sfx.pitch.is_range() {
            sfx.pitch.at(rng.unit())
        } else {
            sfx.pitch.lo
        };
        self.played = 0;
        let length = sfx.length.map(|l| l.at(rng.unit()));
        self.period = if sfx.looped {
            length.map(samples).unwrap_or(0)
        } else {
            0
        };
        self.trigger_layers(sfx, rng, length, bank);
    }

    fn trigger_layers(&mut self, sfx: &Sfx, rng: &mut Rng, length: Option<f32>, bank: &Bank) {
        let pitch = (self.args.pitch / 12.0).exp2();
        self.nlayers = sfx.layers.len();
        self.has_notes = sfx
            .layers
            .iter()
            .any(|l| matches!(l.source, Source::Note(_)));
        if self.has_notes
            && let Some(m) = self.notes.0.as_mut()
        {
            m.start_free();
        }
        for (k, def) in sfx.layers.iter().enumerate() {
            let mut l = LayerState {
                rng: Rng::new(rng.next_u32() as u64),
                noise: Noise::new(),
                ..LayerState::default()
            };
            let note = match def.source {
                Source::Note(i) => bank.notes.get(i),
                _ => None,
            };
            let mut u = || rng.unit();
            // a whole MIDI key of the note's range
            let mut key = note.map_or(60, |n| {
                let span = (n.key_to.saturating_sub(n.key) as f32 + 1.0) * u();
                (n.key + span as u8).min(n.key_to.max(n.key))
            });
            l.source = Some(def.source);
            l.hz = match def.pitch {
                Pitch::None => match def.source {
                    Source::Note(_) => midi_hz(key as f32),
                    Source::Noise(_) => 0.0,
                    _ => 440.0,
                },
                Pitch::Hz(v) => v.at(u()),
                // a semitone pitch in an effect is from A4
                Pitch::Semis(v) => 440.0 * (v.at(u()) / 12.0).exp2(),
            } * pitch;
            if let Some(n) = note {
                if !matches!(def.pitch, Pitch::None) {
                    let k = 69.0 + 12.0 * (l.hz / pitch / 440.0).log2();
                    key = k.round().clamp(0.0, 127.0) as u8;
                }
                l.hz *= (def.tune.at(u()) / 12.0).exp2();
                let vel = n.vel as f32 + (n.vel_to as f32 - n.vel as f32) * u();
                l.note = Some(NoteState {
                    ch: k as u8,
                    key,
                    vel: vel.round() as u8,
                    seed: (u() * 16_777_216.0) as u32,
                    key_hz: midi_hz(key as f32),
                    hold: match n.hold {
                        Some(h) => samples(h.at(u())),
                        None if self.looped => FOREVER,
                        None => samples(0.2),
                    },
                    ..NoteState::default()
                });
                if let (Some(s), Source::Note(i)) = (l.note.as_mut(), def.source) {
                    s.def = i;
                }
            }
            l.glide_k = 1.0;
            if let Some((target, time)) = def.glide {
                let to = match target {
                    Glide::Hz(v) => v.at(u()) * pitch,
                    Glide::Semis(v) => l.hz * (v.at(u()) / 12.0).exp2(),
                };
                let n = samples(time.at(u())).max(1);
                if l.hz > 0.0 && to > 0.0 {
                    l.glide_mult = (to / l.hz).powf(1.0 / n as f32);
                    l.glide_left = n;
                }
            }
            if let Some((rate, depth, after)) = def.vibrato {
                l.vib_rate = rate.at(u()) / RATE as f32;
                l.vib_depth = depth.at(u()) / 1200.0;
                l.vib_after = samples(after.at(u()));
            }
            if let Some((st, n, time)) = def.step_loop {
                l.steps = st;
                l.nsteps = n;
                l.step_len = samples(time.at(u())).max(1);
            }
            l.width = def.width.at(u());
            if let Some((rate, depth)) = def.pwm {
                l.pwm_rate = rate.at(u()) / RATE as f32;
                l.pwm_depth = depth.at(u());
            }
            if let Some((ratio, index)) = def.fm {
                l.fm_index = index.at(u());
                // the layer before is the modulator: it runs at ratio × this pitch
                let r = ratio.at(u());
                let m = &mut self.layers[k - 1];
                m.hz = l.hz * r;
                m.glide_mult = l.glide_mult;
                m.glide_left = l.glide_left;
            }
            l.ring = def.ring;
            l.sync = def.sync;
            l.drive = def.drive.at(u());
            if let Some(f) = def.filter {
                l.mode = Some(match f.kind {
                    FilterKind::Low => Mode::Low,
                    FilterKind::High => Mode::High,
                    FilterKind::Band => Mode::Band,
                    FilterKind::Notch => Mode::Notch,
                });
                l.cutoff = f.cutoff.at(u());
                l.q = f.q.at(u());
                l.sweep_mult = 1.0;
                if let Some((to, time)) = f.sweep {
                    let n = samples(time.at(u())).max(1);
                    l.sweep_mult = (to.at(u()) / l.cutoff).powf(1.0 / n as f32);
                    l.sweep_left = n;
                }
                l.track = f.track.at(u());
            }
            l.cut_curve = def
                .filter
                .and_then(|f| f.curve)
                .filter(|&i| i < bank.curves.len())
                .map_or(NO_CURVE, |i| i as u32);
            if let Some((rate, depth)) = def.lfo_cutoff {
                l.lfo_cut_rate = rate.at(u()) / RATE as f32;
                l.lfo_cut_depth = depth.at(u());
            }
            if let Some((rate, depth)) = def.lfo_gain {
                l.lfo_gain_rate = rate.at(u()) / RATE as f32;
                l.lfo_gain_depth = depth.at(u());
            }
            let sample = matches!(def.source, Source::Sample(_));
            let hold = if let Some(n) = l.note {
                n.hold
            } else if (self.looped && self.period == 0) || (sample && length.is_none()) {
                // a sound file holds until it ends
                FOREVER
            } else {
                length.map(samples).unwrap_or(0)
            };
            l.env = match def.env {
                Env::Curve(i) => match bank.curves.get(i) {
                    Some(c) => Envelope {
                        perc: true,
                        curve: i as u32,
                        clen: samples(c.length),
                        c0: c.points[0],
                        cend: *c.points.last().unwrap(),
                        release: samples(HOLD_FADE),
                        ..Envelope::default()
                    },
                    // an unknown curve is a load error: the layer is silent
                    None => Envelope::default(),
                },
                // a plain note has its instrument's envelope, and the layer
                // ends when its channel is silent
                Env::Hold if l.note.is_some() => Envelope {
                    sustain: 1.0,
                    hold: FOREVER,
                    curve: NO_CURVE,
                    ..Envelope::default()
                },
                Env::Hold => Envelope {
                    attack: samples(HOLD_FADE),
                    decay: 0,
                    sustain: 1.0,
                    hold,
                    release: samples(HOLD_FADE),
                    curve: NO_CURVE,
                    ..Envelope::default()
                },
                Env::Perc { attack, decay } => Envelope {
                    perc: true,
                    curve: NO_CURVE,
                    attack: samples(attack.at(u())),
                    decay: samples(decay.at(u())),
                    ..Envelope::default()
                },
                Env::Adsr {
                    attack,
                    decay,
                    sustain,
                    release,
                } => Envelope {
                    attack: samples(attack.at(u())),
                    decay: samples(decay.at(u())),
                    sustain: sustain.at(u()),
                    hold,
                    release: samples(release.at(u())),
                    curve: NO_CURVE,
                    ..Envelope::default()
                },
            };
            l.env.left = samples(def.delay.at(u()));
            l.own_env = l.note.is_some() && def.env == Env::Hold;
            if let Some(n) = l.note.as_mut() {
                n.on_in = l.env.left;
            }
            let missing = matches!(def.env, Env::Curve(i) if i >= bank.curves.len())
                || matches!(def.source, Source::Wave(i) if i >= bank.waves.len())
                || matches!(def.source, Source::Sample(i) if i >= bank.samples.len())
                || matches!(def.source, Source::Note(i) if i >= bank.notes.len())
                || (l.note.is_some() && self.notes.0.is_none());
            l.stereo = matches!(def.source, Source::Sample(i) if bank.samples.get(i).is_some_and(|s| s.pcm.channels == 2));
            l.env.stage = if missing { Stage::Done } else { Stage::Delay };
            l.gain = def.gain.at(u());
            // drawn only for a range: other sounds keep their random stream
            l.reverb = if def.reverb.is_range() {
                def.reverb.at(u())
            } else {
                def.reverb.lo
            };
            // equal power, unity per channel in the centre
            let pan = (def.pan.at(u()) + self.args.pan).clamp(-1.0, 1.0);
            let x = (pan + 1.0) * 0.25 * PI;
            l.gl = x.cos() * SQRT_2;
            l.gr = x.sin() * SQRT_2;
            l.pm1 = 1.0;
            l.gm1 = 1.0;
            self.layers[k] = l;
        }
    }

    /// A continuous sound follows its source (M 7.6): its gain and pan
    /// glide to these over the next block, and `far` filters its highs.
    pub fn steer(&mut self, gain: f32, pan: f32, far: bool) {
        // equal-power balance from the pan it started with
        let d = (pan - self.args.pan).clamp(-1.0, 1.0);
        let x = (d + 1.0) * 0.25 * PI;
        self.steer_to = [
            gain.max(0.0),
            (x.cos() * SQRT_2).min(1.0),
            (x.sin() * SQRT_2).min(1.0),
        ];
        self.args.far = far;
    }

    /// Stops the voice: held layers release, and with `fade` (samples) the
    /// whole voice fades out linearly.
    pub fn stop(&mut self, fade: u32) {
        self.looped = false;
        self.period = 0;
        for l in &mut self.layers[..self.nlayers] {
            if !l.own_env || l.env.delayed() {
                l.env.release_now();
            }
            if let (Some(n), Some(m)) = (l.note.as_mut(), self.notes.0.as_mut()) {
                n.release(m);
            }
        }
        if fade > 0 && (self.fade_len == 0 || fade < self.fade_left) {
            self.fade_len = fade;
            self.fade_left = fade;
        }
    }

    /// Adds `out.len()` samples (at most [`CONTROL`]) into `out`, and the
    /// layers' own reverb sends into `send`.
    pub fn render(
        &mut self,
        out: &mut [[f32; 2]],
        send: &mut [f32],
        sfx: &Sfx,
        bank: &Bank,
        rng: &mut Rng,
    ) {
        debug_assert!(out.len() <= CONTROL);
        let mut from = 0;
        if self.wait > 0 {
            let w = (self.wait as usize).min(out.len());
            self.wait -= w as u32;
            from = w;
            if from == out.len() {
                return;
            }
        }
        let n = out.len() - from;
        for l in &mut self.layers[..self.nlayers] {
            l.control(n, bank);
            if let Some(m) = self.notes.0.as_mut() {
                l.control_note(m);
            }
        }
        for (j, o) in out[from..].iter_mut().enumerate() {
            let frac = j as f32 / n as f32;
            let mut prev_out = 0.0f32;
            let mut prev_wrapped = false;
            let mut l_sum = 0.0f32;
            let mut r_sum = 0.0f32;
            let mut s_sum = 0.0f32;
            let mut chans = [[0.0f32; 2]; 16];
            if self.has_notes
                && let Some(m) = self.notes.0.as_mut()
            {
                for l in &mut self.layers[..self.nlayers] {
                    let hz = l.hz;
                    if let Some(n) = l.note.as_mut() {
                        n.step(m, bank, hz);
                    }
                }
                m.sample_channels(&mut chans);
            }
            for (k, l) in self.layers[..self.nlayers].iter_mut().enumerate() {
                let x = l.sample(prev_out, prev_wrapped, frac, bank, chans[k & 15]);
                prev_out = l.out;
                prev_wrapped = l.wrapped;
                l_sum += x * l.gl;
                r_sum += l.right * l.gr;
                s_sum += (x * l.gl + l.right * l.gr) * 0.5 * l.reverb;
            }
            let t = (j + 1) as f32 / n as f32;
            let st = |k: usize| self.steer[k] + (self.steer_to[k] - self.steer[k]) * t;
            let (sg, sl, sr) = (st(0), st(1), st(2));
            let mut g = self.gain * sg;
            if self.fade_in_left > 0 {
                g *= 1.0 - self.fade_in_left as f32 / self.args.fade_in as f32;
                self.fade_in_left -= 1;
            }
            if self.fade_len > 0 {
                g *= self.fade_left as f32 / self.fade_len as f32;
                self.fade_left = self.fade_left.saturating_sub(1);
            }
            let (mut l_out, mut r_out) = (l_sum * g * sl, r_sum * g * sr);
            if self.args.far {
                // two one-pole stages: 12 dB an octave over the cutoff
                let a = far_coefficient();
                for (x, st) in [(&mut l_out, 0), (&mut r_out, 1)] {
                    let f = &mut self.far[st];
                    f[0] += a * (*x - f[0]);
                    f[1] += a * (f[0] - f[1]);
                    *x = f[1];
                }
            }
            send[from + j] += s_sum * g;
            o[0] += l_out;
            o[1] += r_out;
        }
        self.steer = self.steer_to;
        self.played = self.played.saturating_add(n as u32);
        if self.fade_len > 0 && self.fade_left == 0 {
            self.active = false;
            return;
        }
        if self.period > 0 && self.played >= self.period {
            // a loop with a length starts its layers again, drawn anew
            self.played = 0;
            let length = Some(self.period as f32 / RATE as f32);
            self.trigger_layers(sfx, rng, length, bank);
            return;
        }
        if self.layers[..self.nlayers]
            .iter()
            .all(|l| l.env.stage == Stage::Done)
        {
            self.active = false;
        }
    }
}

impl LayerState {
    /// The modulators at the end of the next `n` samples.
    fn control(&mut self, n: usize, bank: &Bank) {
        self.pm0 = self.pm1;
        self.gm0 = self.gm1;
        if self.env.delayed() || self.env.stage == Stage::Done {
            return;
        }
        let end = self.t + n as u32;
        let secs = end as f32 / RATE as f32;
        if self.env.stage == Stage::Curve {
            let c = &bank.curves[self.env.curve as usize];
            self.env.inc = (c.at(secs) - self.env.level) / n as f32;
        }
        let mut oct = 0.0;
        if self.vib_depth != 0.0 && end > self.vib_after {
            self.vib_phase += self.vib_rate * n as f32;
            self.vib_phase -= self.vib_phase.floor();
            oct += self.vib_depth * dsp::sine(self.vib_phase);
        }
        if self.nsteps > 0 {
            self.step_at += n as u32;
            while self.step_at >= self.step_len {
                self.step_at -= self.step_len;
                self.step = (self.step + 1) % self.nsteps;
            }
            oct += self.steps[self.step as usize] as f32 / 12.0;
        }
        self.pm1 = oct.exp2();
        self.gm1 = 1.0;
        if self.lfo_gain_depth != 0.0 {
            let ph = self.lfo_gain_rate * end as f32;
            self.gm1 = (1.0 + self.lfo_gain_depth * dsp::sine(ph - ph.floor())).max(0.0);
        }
        if self.mode.is_some() {
            let mut c = self.cutoff;
            if self.sweep_left > 0 {
                let k = (n as u32).min(self.sweep_left);
                self.cutoff *= self.sweep_mult.powi(k as i32);
                self.sweep_left -= k;
                c = self.cutoff;
            }
            if let Some(curve) = bank.curves.get(self.cut_curve as usize) {
                // from 20 Hz at 0 % to the cutoff at 100 %, even in octaves
                c = 20.0 * (self.cutoff / 20.0).max(1.0).powf(curve.at(secs));
            }
            if self.track != 0.0 && self.hz > 0.0 {
                c *= (self.hz * self.glide_k * self.pm1 / 261.63).powf(self.track);
            }
            if self.lfo_cut_depth != 0.0 {
                let ph = self.lfo_cut_rate * end as f32;
                c += self.lfo_cut_depth * dsp::sine(ph - ph.floor());
            }
            self.svf.set(c, self.q);
            // the right channel of a note or a stereo file has its own filter
            self.svf_r.set(c, self.q);
        }
    }

    /// A `note`'s pitch follows the layer's, and it ends as its channel
    /// falls silent (or its channel as the layer's envelope ends).
    fn control_note(&mut self, mds: &mut midisidious::Mds) {
        let hz = self.hz * self.glide_k * self.pm1;
        let Some(n) = self.note.as_mut() else {
            return;
        };
        if self.env.stage == Stage::Done {
            if n.stage != NoteStage::Off {
                n.stage = NoteStage::Off;
                mds.control_change(n.ch, 120, 0);
            }
            return;
        }
        match n.stage {
            NoteStage::Wait => {}
            _ if !mds.channel_active(n.ch) => {
                n.stage = NoteStage::Off;
                self.env.enter(Stage::Done);
            }
            _ => n.tune(mds, hz),
        }
    }

    #[inline]
    fn sample(
        &mut self,
        prev: f32,
        prev_wrapped: bool,
        i: f32,
        bank: &Bank,
        chan: [f32; 2],
    ) -> f32 {
        self.right = 0.0;
        let Some(source) = self.source else {
            return 0.0;
        };
        let env = self.env.next();
        if self.env.delayed() || (env == 0.0 && self.env.stage == Stage::Done) {
            self.out = 0.0;
            self.wrapped = false;
            return 0.0;
        }
        self.t += 1;
        if self.glide_left > 0 {
            self.glide_k *= self.glide_mult;
            self.glide_left -= 1;
        }
        let hz = self.hz * self.glide_k * (self.pm0 + (self.pm1 - self.pm0) * i);
        let dt = hz / RATE as f32;
        if self.sync && prev_wrapped {
            self.phase = 0.0;
        }
        let mut p = self.phase;
        if self.fm_index != 0.0 {
            p += self.fm_index * prev / (2.0 * PI);
            p -= p.floor();
        }
        let mut xr = None;
        let x = match source {
            Source::Wave(w) => bank.waves[w].at(p, hz),
            Source::Sample(k) => {
                let (l, r) = self.read_sample(&bank.samples[k], hz);
                xr = r;
                l
            }
            Source::Note(_) => {
                xr = Some(chan[1] * NOTE_LEVEL);
                chan[0] * NOTE_LEVEL
            }
            Source::Sine => dsp::sine(p),
            Source::Triangle => dsp::triangle(p),
            Source::Saw => dsp::saw(p, dt),
            Source::Pulse => {
                let mut w = self.width;
                if self.pwm_depth != 0.0 {
                    let u = self.pwm_rate * self.t as f32;
                    w += self.pwm_depth * dsp::triangle(u - u.floor());
                    w = w.clamp(0.02, 0.98);
                }
                dsp::pulse(p, dt, w)
            }
            Source::Noise(kind) => {
                let rng = &mut self.rng;
                match kind {
                    NoiseKind::White => self.noise.clocked(hz, |_| Noise::white(rng)),
                    NoiseKind::Pink => self.noise.clocked(hz, |n| n.pink(rng)),
                    NoiseKind::Brown => self.noise.clocked(hz, |n| n.brown(rng)),
                    // the LFSR always steps at its clock (A4 without a pitch)
                    NoiseKind::Metal => self
                        .noise
                        .clocked(if hz > 0.0 { hz } else { 440.0 }, |n| n.metal()),
                }
            }
        };
        self.phase += dt;
        self.wrapped = self.phase >= 1.0;
        self.phase -= self.phase.floor();
        let mut x = dsp::drive(x, self.drive);
        if self.ring {
            x *= prev;
        }
        if let Some(mode) = self.mode {
            x = self.svf.run(x, mode);
        }
        x *= env;
        self.out = x;
        let g = self.gain * (self.gm0 + (self.gm1 - self.gm0) * i);
        self.right = match xr {
            Some(r) => {
                let mut r = dsp::drive(r, self.drive);
                if self.ring {
                    r *= prev;
                }
                if let Some(mode) = self.mode {
                    r = self.svf_r.run(r, mode);
                }
                r * env * g
            }
            None => x * g,
        };
        x * g
    }

    /// One frame of a sound file at `hz` (440 Hz plays it as it is),
    /// Hermite between frames; the right channel if it has two.
    #[inline]
    fn read_sample(&mut self, s: &Sample, hz: f32) -> (f32, Option<f32>) {
        let pcm = &*s.pcm;
        let have = pcm.frames();
        let done = pcm.done();
        let rate = pcm.rate as f64;
        let end = match s.loop_to {
            Some(t) if s.looped => ((t as f64 * rate) as usize).min(have),
            _ => have,
        };
        let from = (s.loop_from as f64 * rate) as usize;
        let pos = self.spos;
        let i0 = pos as usize;
        if i0 + 2 >= have && !done {
            // a stream not decoded this far: silence, and it waits
            pcm.underrun();
            return (0.0, self.stereo.then_some(0.0));
        }
        if i0 >= end {
            if s.looped && end > from {
                self.spos = from as f64 + (pos - end as f64) % (end - from) as f64;
            } else {
                self.env.enter(Stage::Done);
            }
            return (0.0, self.stereo.then_some(0.0));
        }
        let t = (pos - i0 as f64) as f32;
        let at = |k: isize, c: usize| -> f32 {
            let mut k = k.max(0) as usize;
            if s.looped && k >= end && end > from {
                k = from + (k - end) % (end - from);
            }
            pcm.get(k, c)
        };
        let i = i0 as isize;
        let ch = |c: usize| hermite(at(i - 1, c), at(i, c), at(i + 1, c), at(i + 2, c), t);
        self.spos += rate / RATE as f64 * (hz as f64 / 440.0);
        (ch(0), self.stereo.then(|| ch(1)))
    }
}
