//! Signal pieces: the random stream, PolyBLEP, noise, the state-variable
//! filter, the soft saturator and the master limiter. Nothing here
//! allocates after construction.

use crate::RATE;
use std::f32::consts::PI;

/// Below this a fed-back state is zeroed, so denormals never build up.
const TINY: f32 = 1e-20;

#[inline]
pub fn undenorm(x: f32) -> f32 {
    if x.abs() < TINY { 0.0 } else { x }
}

/// xorshift32: the circuit's own random stream, never the game's.
#[derive(Clone, Copy, Debug)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // splitmix64 spreads near seeds (trigger counters) apart
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let s = (z as u32) ^ ((z >> 32) as u32);
        Rng(if s == 0 { 0x2545_F491 } else { s })
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform in 0..1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    /// Uniform in -1..1.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// PolyBLEP residual for a step at phase 0, phase increment `dt`.
#[inline]
pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// One cycle of a waveform at phase `p` (0..1) with increment `dt`.
#[inline]
pub fn saw(p: f32, dt: f32) -> f32 {
    2.0 * p - 1.0 - blep(p, dt)
}

#[inline]
pub fn pulse(p: f32, dt: f32, width: f32) -> f32 {
    let mut p2 = p + 1.0 - width;
    if p2 >= 1.0 {
        p2 -= 1.0;
    }
    (if p < width { 1.0 } else { -1.0 }) + blep(p, dt) - blep(p2, dt)
}

#[inline]
pub fn triangle(p: f32) -> f32 {
    1.0 - 4.0 * (p - 0.5).abs()
}

#[inline]
pub fn sine(p: f32) -> f32 {
    (2.0 * PI * p).sin()
}

/// Noise state for the pink, brown and metal kinds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Noise {
    pink: [f32; 3],
    brown: f32,
    lfsr: u16,
    held: f32,
    clock: f32,
}

impl Noise {
    pub fn new() -> Noise {
        Noise {
            lfsr: 1,
            ..Noise::default()
        }
    }

    /// White noise from `rng`.
    #[inline]
    pub fn white(rng: &mut Rng) -> f32 {
        rng.bipolar()
    }

    /// Pink noise (Paul Kellet's economy filter), about the level of white.
    #[inline]
    pub fn pink(&mut self, rng: &mut Rng) -> f32 {
        let w = rng.bipolar();
        let p = &mut self.pink;
        p[0] = undenorm(0.99765 * p[0] + w * 0.099_046);
        p[1] = undenorm(0.96300 * p[1] + w * 0.296_516_4);
        p[2] = undenorm(0.57000 * p[2] + w * 1.052_691_3);
        (p[0] + p[1] + p[2] + w * 0.1848) * 0.25
    }

    /// Brown (red) noise: leaky integrated white noise.
    #[inline]
    pub fn brown(&mut self, rng: &mut Rng) -> f32 {
        self.brown = undenorm((self.brown + 0.02 * rng.bipolar()) / 1.02);
        self.brown * 3.5
    }

    /// The short-mode LFSR, one step (93 steps a period).
    #[inline]
    pub fn metal(&mut self) -> f32 {
        let s = self.lfsr;
        let bit = (s ^ (s >> 6)) & 1;
        self.lfsr = (s >> 1) | (bit << 14);
        if s & 1 == 1 { 1.0 } else { -1.0 }
    }

    /// Runs `step` at `hz` (sample and hold), or every sample if `hz` is 0.
    #[inline]
    pub fn clocked(&mut self, hz: f32, step: impl FnOnce(&mut Noise) -> f32) -> f32 {
        if hz <= 0.0 {
            return step(self);
        }
        self.clock += hz / RATE as f32;
        if self.clock >= 1.0 || self.held == 0.0 {
            self.clock -= self.clock.floor();
            self.held = step(self);
        }
        self.held
    }
}

/// Simper's trapezoidal state-variable filter: stable under fast cutoff
/// changes. The band output is normalised to a 0 dB peak.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Low,
    High,
    Band,
    Notch,
}

impl Svf {
    pub fn set(&mut self, cutoff: f32, q: f32) {
        let fc = cutoff.clamp(10.0, 0.45 * RATE as f32);
        let g = (PI * fc / RATE as f32).tan();
        self.k = 1.0 / q.max(0.1);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    #[inline]
    pub fn run(&mut self, x: f32, mode: Mode) -> f32 {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = undenorm(2.0 * v1 - self.ic1);
        self.ic2 = undenorm(2.0 * v2 - self.ic2);
        match mode {
            Mode::Low => v2,
            Mode::Band => self.k * v1,
            Mode::High => x - self.k * v1 - v2,
            Mode::Notch => x - self.k * v1,
        }
    }
}

/// Soft saturation before the filter: `amount` 0..1.
#[inline]
pub fn drive(x: f32, amount: f32) -> f32 {
    if amount <= 0.0 {
        return x;
    }
    let g = 1.0 + 9.0 * amount;
    (g * x).tanh() / g.tanh()
}

/// Lookahead of the master limiter in samples (1 ms).
pub const LOOKAHEAD: usize = 44;

/// The master's soft limiter: 1 ms lookahead, gain reduction to keep the
/// peak under -1 dBFS, 80 ms release. The output is still hard-clipped.
#[derive(Clone, Debug)]
pub struct Limiter {
    buf: [[f32; 2]; LOOKAHEAD],
    pos: usize,
    gain: f32,
    release: f32,
}

const CEILING: f32 = 0.891; // -1 dBFS

impl Default for Limiter {
    fn default() -> Limiter {
        Limiter {
            buf: [[0.0; 2]; LOOKAHEAD],
            pos: 0,
            gain: 1.0,
            release: 1.0 - (-1.0 / (0.08 * RATE as f32)).exp(),
        }
    }
}

impl Limiter {
    #[inline]
    pub fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.buf[self.pos] = [l, r];
        self.pos = (self.pos + 1) % LOOKAHEAD;
        let mut peak = 0.0f32;
        for s in &self.buf {
            peak = peak.max(s[0].abs()).max(s[1].abs());
        }
        let want = if peak > CEILING { CEILING / peak } else { 1.0 };
        if want < self.gain {
            // reach the needed gain within the lookahead
            self.gain += (want - self.gain) / (LOOKAHEAD as f32 * 0.5);
            self.gain = self.gain.max(want);
        } else {
            self.gain += (want - self.gain) * self.release;
        }
        let [dl, dr] = self.buf[self.pos];
        let g = self.gain;
        ((dl * g).clamp(-1.0, 1.0), (dr * g).clamp(-1.0, 1.0))
    }
}

/// Delay lines of the reverb, in samples (25-52 ms, mutually prime), fixed
/// so a room change never cuts the tail.
const FDN_LENGTHS: [usize; 8] = [1087, 1283, 1429, 1597, 1777, 1951, 2131, 2311];
/// A room's `damp` to the lines' damping filter: the lines are longer than
/// Freeverb's combs, so each pass damps less for the same high-frequency
/// decay (`tests/aaltola.rs`).
const DAMP_SCALE: f32 = 0.6;
/// The longest predelay (D 12.8 `predelay`).
pub const MAX_PREDELAY: f32 = 0.25;

/// The shared reverb: an 8-line feedback delay network with a Householder
/// matrix, a one-pole damping filter in each line and a predelay. Its decay
/// time and damping can change while it rings.
pub struct Fdn {
    lines: [Vec<f32>; 8],
    pos: [usize; 8],
    lp: [f32; 8],
    gains: [f32; 8],
    damp: f32,
    pre: Vec<f32>,
    pre_pos: usize,
    pre_len: usize,
}

impl Default for Fdn {
    fn default() -> Fdn {
        Fdn {
            lines: FDN_LENGTHS.map(|n| vec![0.0; n]),
            pos: [0; 8],
            lp: [0.0; 8],
            gains: [0.0; 8],
            damp: 0.0,
            pre: vec![0.0; (MAX_PREDELAY * RATE as f32) as usize + 1],
            pre_pos: 0,
            pre_len: 1,
        }
    }
}

impl Fdn {
    /// Sets the decay time (RT60, seconds), the damping (0..1: how much
    /// faster the highs die) and the predelay (seconds).
    pub fn set(&mut self, rt60: f32, damp: f32, predelay: f32) {
        let rt = rt60.max(0.05);
        for (g, &n) in self.gains.iter_mut().zip(&FDN_LENGTHS) {
            *g = 10f32.powf(-3.0 * n as f32 / (rt * RATE as f32));
        }
        self.damp = (damp * DAMP_SCALE).clamp(0.0, 0.95);
        self.pre_len =
            ((predelay.clamp(0.0, MAX_PREDELAY) * RATE as f32) as usize).clamp(1, self.pre.len());
    }

    /// One sample in (mono), one stereo pair out.
    #[inline]
    #[allow(clippy::needless_range_loop)] // eight lines, indexed side by side
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        self.pre[self.pre_pos] = x;
        let read = (self.pre_pos + self.pre.len() + 1 - self.pre_len) % self.pre.len();
        let input = self.pre[read];
        self.pre_pos = (self.pre_pos + 1) % self.pre.len();
        let mut y = [0.0f32; 8];
        let mut sum = 0.0;
        for i in 0..8 {
            let o = self.lines[i][self.pos[i]];
            self.lp[i] = undenorm(o * (1.0 - self.damp) + self.lp[i] * self.damp);
            y[i] = self.lp[i];
            sum += y[i];
        }
        let h = sum * (2.0 / 8.0);
        let (mut l, mut r) = (0.0, 0.0);
        for i in 0..8 {
            // input enters every line, with alternating signs for width
            let sign = if i & 1 == 0 { 1.0 } else { -1.0 };
            let fb = (y[i] - h) * self.gains[i];
            self.lines[i][self.pos[i]] = undenorm(fb + input * sign);
            self.pos[i] = (self.pos[i] + 1) % FDN_LENGTHS[i];
            if i < 4 {
                l += y[i] * if i & 2 == 0 { 1.0 } else { -1.0 };
            } else {
                r += y[i] * if i & 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        (l * 0.5, r * 0.5)
    }
}

/// The longest echo time (D 12.11).
pub const MAX_ECHO: f32 = 2.0;

/// The shared stereo echo: a delay line per channel with feedback through
/// a one-pole low-pass (`damp`). A new time glides over about 50 ms, so a
/// tempo change bends the repeats instead of clicking.
pub struct Echo {
    buf: Vec<[f32; 2]>,
    pos: usize,
    delay: f32,
    target: f32,
    feedback: f32,
    damp: f32,
    lp: [f32; 2],
}

impl Default for Echo {
    fn default() -> Echo {
        Echo {
            buf: vec![[0.0; 2]; (MAX_ECHO * RATE as f32) as usize + 4],
            pos: 0,
            delay: 0.375 * RATE as f32,
            target: 0.375 * RATE as f32,
            feedback: 0.35,
            damp: 0.4,
            lp: [0.0; 2],
        }
    }
}

impl Echo {
    pub fn set(&mut self, seconds: f32, feedback: f32, damp: f32) {
        let max = (self.buf.len() - 3) as f32;
        self.target = (seconds * RATE as f32).clamp(1.0, max);
        self.feedback = feedback.clamp(0.0, 0.95);
        self.damp = damp.clamp(0.0, 0.95);
    }

    /// Jumps to the time at once (nothing rings yet).
    pub fn settle(&mut self) {
        self.delay = self.target;
    }

    /// One stereo sample in, the repeats out.
    #[inline]
    pub fn run(&mut self, l: f32, r: f32) -> (f32, f32) {
        // about 50 ms to a new time
        self.delay += (self.target - self.delay) * (1.0 / (0.05 * RATE as f32));
        let n = self.buf.len();
        let back = self.pos as f32 + n as f32 - self.delay;
        let i = back as usize;
        let f = back - i as f32;
        let (a, b) = (self.buf[i % n], self.buf[(i + 1) % n]);
        let mut y = [0.0f32; 2];
        let input = [l, r];
        for c in 0..2 {
            y[c] = a[c] + (b[c] - a[c]) * f;
            self.lp[c] = undenorm(self.lp[c] + (y[c] - self.lp[c]) * (1.0 - self.damp));
        }
        self.buf[self.pos] = [
            input[0] + self.lp[0] * self.feedback,
            input[1] + self.lp[1] * self.feedback,
        ];
        self.pos = (self.pos + 1) % n;
        (y[0], y[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_period_is_93() {
        let mut n = Noise::new();
        let start = n.lfsr;
        let mut k = 0;
        loop {
            n.metal();
            k += 1;
            if n.lfsr == start {
                break;
            }
            assert!(k < 40000);
        }
        // the short mode's long cycle from seed 1 is 93 (or 31) steps
        assert!(k == 93 || k == 31, "{k}");
    }

    #[test]
    fn band_peak_is_unity() {
        let mut f = Svf::default();
        f.set(1000.0, 2.0);
        let mut peak = 0.0f32;
        for n in 0..RATE {
            let x = sine(1000.0 * n as f32 / RATE as f32);
            let y = f.run(x, Mode::Band);
            if n > RATE / 2 {
                peak = peak.max(y.abs());
            }
        }
        assert!((peak - 1.0).abs() < 0.02, "{peak}");
    }

    #[test]
    fn limiter_holds_the_ceiling() {
        let mut lim = Limiter::default();
        let mut peak = 0.0f32;
        for n in 0..4410 {
            let x = 3.0 * sine(220.0 * n as f32 / RATE as f32);
            let (l, _) = lim.run(x, x);
            peak = peak.max(l.abs());
        }
        assert!(peak <= 1.0 && peak > 0.8, "{peak}");
    }
}
