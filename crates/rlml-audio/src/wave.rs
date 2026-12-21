//! Drawn waves (D 12.6 `wave`): one cycle, made band-limited.
//!
//! A drawing's columns are joined by straight lines into one cycle, and
//! its harmonics are taken from that. Each of [`TABLES`] tables holds the
//! cycle with the harmonics of the one before divided by √2 (512, 362,
//! 256, … 1), and a voice reads the two tables whose highest harmonic
//! stays under [`TOP`], blending them across the half octave, so a glide
//! never jumps and no harmonic folds back.

use std::f32::consts::TAU;

/// Samples in one table.
pub const SIZE: usize = 2048;
/// Tables, half an octave apart, from 512 harmonics down to 1.
pub const TABLES: usize = 19;
/// The highest harmonic a table read may hold, in Hz.
pub const TOP: f32 = 19_000.0;
const MOST: usize = 512;

/// A wave's tables, one after another.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub name: String,
    pub tables: Vec<f32>,
}

impl Wave {
    /// Builds the tables from one cycle's column values (-1..1).
    pub fn new(name: String, columns: &[f32]) -> Wave {
        // the cycle as straight lines between columns, closed back to the start
        let n = columns.len();
        let cycle: Vec<f32> = (0..SIZE)
            .map(|i| {
                let x = i as f32 * n as f32 / SIZE as f32;
                let k = x as usize % n;
                let f = x - x.floor();
                columns[k] + (columns[(k + 1) % n] - columns[k]) * f
            })
            .collect();
        // its harmonics (without the constant)
        let mut re = vec![0.0f32; MOST + 1];
        let mut im = vec![0.0f32; MOST + 1];
        for h in 1..=MOST {
            let (mut a, mut b) = (0.0f64, 0.0f64);
            for (i, &y) in cycle.iter().enumerate() {
                let ph = TAU as f64 * h as f64 * i as f64 / SIZE as f64;
                a += y as f64 * ph.cos();
                b += y as f64 * ph.sin();
            }
            re[h] = (a * 2.0 / SIZE as f64) as f32;
            im[h] = (b * 2.0 / SIZE as f64) as f32;
        }
        let cos: Vec<f32> = (0..SIZE)
            .map(|i| (TAU * i as f32 / SIZE as f32).cos())
            .collect();
        let sin: Vec<f32> = (0..SIZE)
            .map(|i| (TAU * i as f32 / SIZE as f32).sin())
            .collect();
        let mut tables = vec![0.0f32; SIZE * TABLES];
        for t in 0..TABLES {
            let top = harmonics(t);
            let table = &mut tables[t * SIZE..(t + 1) * SIZE];
            for h in 1..=top {
                if re[h] == 0.0 && im[h] == 0.0 {
                    continue;
                }
                for (i, v) in table.iter_mut().enumerate() {
                    let k = (h * i) % SIZE;
                    *v += re[h] * cos[k] + im[h] * sin[k];
                }
            }
        }
        Wave { name, tables }
    }

    /// The wave at phase `p` (0..1) for a pitch of `hz`.
    #[inline]
    pub fn at(&self, p: f32, hz: f32) -> f32 {
        // tables k and k+1, where k's top harmonic is at most TOP
        let kf = (2.0 * (MOST as f32 * hz.max(1.0) / TOP).log2()).clamp(0.0, (TABLES - 1) as f32);
        let k = (kf.ceil() as usize).min(TABLES - 1);
        let frac = if k == 0 { 0.0 } else { kf - (k - 1) as f32 };
        let a = self.read(k, p);
        if k + 1 >= TABLES || frac <= 0.0 {
            return a;
        }
        a + (self.read(k + 1, p) - a) * frac
    }

    #[inline]
    fn read(&self, k: usize, p: f32) -> f32 {
        let t = &self.tables[k * SIZE..(k + 1) * SIZE];
        let x = p * SIZE as f32;
        let i = x as usize % SIZE;
        let f = x - x.floor();
        t[i] + (t[(i + 1) % SIZE] - t[i]) * f
    }
}

/// The highest harmonic of table `t`.
fn harmonics(t: usize) -> usize {
    ((MOST as f32 / 2f32.powf(t as f32 / 2.0)).floor() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;

    #[test]
    fn a_square_keeps_under_the_top() {
        // a square: half up, half down
        let mut cols = vec![1.0f32; 8];
        cols.extend(vec![-1.0f32; 8]);
        let w = Wave::new("SQ".into(), &cols);
        // at 3 kHz: harmonics up to 19 kHz (1, 3, 5) and no more
        let hz = 3000.0;
        let n = 4410;
        let x: Vec<f32> = (0..n)
            .map(|i| w.at((i as f32 * hz / RATE as f32).fract(), hz))
            .collect();
        let power = |f: f32| {
            let (mut a, mut b) = (0.0f32, 0.0f32);
            for (i, &y) in x.iter().enumerate() {
                let ph = TAU * f * i as f32 / RATE as f32;
                a += y * ph.cos();
                b += y * ph.sin();
            }
            (a * a + b * b).sqrt() * 2.0 / n as f32
        };
        // a drawn square's harmonics are 4/(πh) less the slope of its edges
        assert!(power(3000.0) > 1.2, "{}", power(3000.0));
        assert!(power(9000.0) > 0.35, "{}", power(9000.0));
        // 15 kHz is in the last half octave under the top: it fades out there
        assert!(power(15000.0) > 0.05, "{}", power(15000.0));
        // nothing over the top (21 kHz), nor folded back (27 kHz to 17.1 kHz)
        assert!(power(21000.0) < 0.01 && power(17100.0) < 0.01);
    }

    #[test]
    fn tables_blend_across_an_octave() {
        let cols: Vec<f32> = (0..32).map(|i| 1.0 - 2.0 * i as f32 / 32.0).collect();
        let w = Wave::new("SAW".into(), &cols);
        // no jump in level when the pitch crosses from one table to the next
        let edge = TOP * 8.0 / MOST as f32;
        let level = |hz: f32| {
            (0..200)
                .map(|i| w.at(i as f32 / 200.0, hz).powi(2))
                .sum::<f32>()
        };
        let (a, b) = (level(edge * 0.999), level(edge * 1.001));
        assert!((a / b - 1.0).abs() < 0.01, "{a} {b}");
    }
}
