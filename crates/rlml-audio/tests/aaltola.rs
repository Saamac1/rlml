//! Kapteeni Aaltola's effects as `sfx` data against synth.c's own renders
//! (RLML-aanipiiri, vaihe 3). The noise streams differ, so the sounds are
//! compared by length, loudness and octave-band energy, not by samples.
//!
//! The references are made with `make -C crates/rlml-audio/tools`.

use rlml_audio::dsp::{Mode, Svf};
use rlml_audio::{Engine, RATE, parse, wav};
use std::path::Path;

const BANDS: [f32; 8] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];

struct Profile {
    /// Seconds until the sound falls under -60 dB for good.
    length: f32,
    /// RMS over the first `length` in dB.
    rms: f32,
    /// Energy per octave band in dB.
    bands: [f32; 8],
}

fn db(x: f64) -> f32 {
    (10.0 * x.max(1e-20).log10()) as f32
}

fn profile(x: &[f32]) -> Profile {
    let end = x
        .iter()
        .rposition(|s| s.abs() > 1e-3)
        .map(|i| i + 1)
        .unwrap_or(0);
    let x = &x[..end];
    let rms = db(x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64);
    let mut bands = [0.0; 8];
    for (b, &fc) in BANDS.iter().enumerate() {
        let mut f = Svf::default();
        f.set(fc, std::f32::consts::SQRT_2);
        let e: f64 = x
            .iter()
            .map(|&s| (f.run(s, Mode::Band) as f64).powi(2))
            .sum();
        bands[b] = db(e / x.len().max(1) as f64);
    }
    Profile {
        length: end as f32 / RATE as f32,
        rms,
        bands,
    }
}

fn reference(name: &str) -> Vec<f32> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/reference/aaltola")
        .join(format!("{name}.wav"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let (rate, channels, s) = wav::read(&bytes).unwrap();
    assert_eq!((rate, channels), (RATE, 1));
    s
}

fn bank() -> parse::Read {
    let src = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/examples/aaltola/sfx.rlml"),
    )
    .unwrap();
    parse::read(&src, false)
}

fn ranged(name: &str) -> bool {
    let r = bank();
    let s = &r.bank.sfx[r.bank.find(&format!("SFX.{name}")).unwrap()];
    s.layers.iter().any(|l| {
        let f = l.filter.map(|f| f.cutoff.is_range()).unwrap_or(false);
        f || matches!(l.pitch, rlml_audio::bank::Pitch::Hz(v) if v.is_range())
    })
}

fn ours(name: &str) -> Vec<f32> {
    let r = bank();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let i = r
        .bank
        .find(&format!("SFX.{name}"))
        .unwrap_or_else(|| panic!("no SFX.{name}"));
    let mut e = Engine::new(r.bank, 1);
    let st = e.render_one(i, 10.0);
    st.chunks(2).map(|c| c[0]).collect()
}

#[test]
fn matches_synth_c() {
    let mut bad = vec![];
    let mut report = String::new();
    for name in [
        "STEP",
        "STEP.CAVE_FLOOR",
        "BUMP",
        "TREASURE",
        "KEY",
        "AMULET",
        "CHEST",
        "DOOR",
        "DOOR_CLOSE",
        "UNLOCK",
        "TRAVEL",
        "HIMMELI",
    ] {
        let a = profile(&reference(name));
        let b = profile(&ours(name));
        let top = a.bands.iter().cloned().fold(f32::MIN, f32::max);
        report += &format!(
            "{name:16} length {:.3}/{:.3} s  rms {:6.1}/{:6.1} dB  bands",
            a.length, b.length, a.rms, b.rms
        );
        // `env A D` falls 60 dB in D, synth.c to an absolute -80 dB, so a loud
        // layer rings a little longer here
        // a drawn curve is linear and stops at its lowest row (-27 dB for
        // CURVE.BELL), while synth.c falls on to -80 dB: its tail is 0.5 s
        // shorter
        let length_tol = if name == "HIMMELI" { 0.6 } else { 0.04 };
        let mut ok = (a.length - b.length).abs() < length_tol && (a.rms - b.rms).abs() < 1.5;
        // a range (`650..900hz`) is drawn differently from synth.c's draw
        let tol = if ranged(name) { 5.0 } else { 3.0 };
        for k in 0..BANDS.len() {
            let d = b.bands[k] - a.bands[k];
            report += &format!(" {d:+5.1}");
            // only bands that carry the sound are compared
            if a.bands[k] > top - 24.0 && d.abs() > tol {
                ok = false;
            }
        }
        report += "\n";
        if !ok {
            bad.push(name);
        }
    }
    println!("reference/ours, band difference ours−reference in dB\n{report}");
    assert!(bad.is_empty(), "differ from synth.c: {bad:?}\n{report}");
}

/// Energy in dB of `x[from..to]` (seconds) in each octave band, and overall.
fn window(x: &[f32], from: f32, to: f32) -> (f32, [f32; 8]) {
    let a = ((from * RATE as f32) as usize).min(x.len());
    let b = ((to * RATE as f32) as usize).min(x.len());
    let p = profile_all(&x[a..b]);
    (p.rms, p.bands)
}

/// As `profile`, but over the whole slice (no trimming at -60 dB).
fn profile_all(x: &[f32]) -> Profile {
    let rms = db(x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64);
    let mut bands = [0.0; 8];
    for (b, &fc) in BANDS.iter().enumerate() {
        let mut f = Svf::default();
        f.set(fc, std::f32::consts::SQRT_2);
        let e: f64 = x
            .iter()
            .map(|&s| (f.run(s, Mode::Band) as f64).powi(2))
            .sum();
        bands[b] = db(e / x.len().max(1) as f64);
    }
    Profile {
        length: x.len() as f32 / RATE as f32,
        rms,
        bands,
    }
}

/// Plays `sfx` in `room` (or an ambience in it) and returns the mono mix.
fn in_room(room: &str, sfx: Option<&str>, ambience: Option<&str>, seconds: f32) -> Vec<f32> {
    let r = bank();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let room = r.bank.find_room(room);
    let sfx = sfx.map(|s| r.bank.find(s).unwrap());
    let amb = ambience.map(|s| r.bank.find(s).unwrap());
    let mut e = Engine::new(r.bank, 1);
    let fade = (1.2 * RATE as f32) as u32;
    e.set_room(room, if amb.is_some() { fade } else { 0 });
    if let Some(a) = amb {
        e.set_ambience(Some(a), fade);
    }
    if let Some(s) = sfx {
        e.play(s, Default::default(), 0);
    }
    e.render_for(seconds)
        .chunks(2)
        .map(|c| (c[0] + c[1]) * 0.5)
        .collect()
}

#[test]
fn reverb_matches_synth_c() {
    let mut report = String::new();
    let mut bad = vec![];
    for (name, room, sfx) in [
        ("REVERB.CAVE.KEY", "ROOM.CAVE", "SFX.KEY"),
        ("REVERB.HOLD.KEY", "ROOM.HOLD", "SFX.KEY"),
        ("REVERB.CAVE.TREASURE", "ROOM.CAVE", "SFX.TREASURE"),
    ] {
        let a = reference(name);
        let b = in_room(room, Some(sfx), None, 3.0);
        // the tail after the dry sound, in three windows: level and decay
        report += &format!("{name:22}");
        for (from, to) in [(0.4, 0.8), (0.8, 1.2), (1.2, 1.6)] {
            let (ra, ba) = window(&a, from, to);
            let (rb, bb) = window(&b, from, to);
            report += &format!("  {from:.1}s {ra:6.1}/{rb:6.1}");
            // under -100 dB the reference is its own 16-bit floor
            if ra < -100.0 {
                continue;
            }
            if (ra - rb).abs() > 3.0 {
                bad.push(format!("{name} {from}s"));
            }
            let top = ba.iter().cloned().fold(f32::MIN, f32::max);
            // up to 8 kHz: above it synth.c's Freeverb combs ring on, which an
            // FDN does not copy
            for k in 0..7 {
                if ba[k] > top - 20.0 && (ba[k] - bb[k]).abs() > 6.0 {
                    bad.push(format!(
                        "{name} {from}s band {} {:+.1}",
                        BANDS[k],
                        bb[k] - ba[k]
                    ));
                }
            }
        }
        report += "\n";
    }
    println!("tail rms reference/ours dB\n{report}");
    assert!(bad.is_empty(), "{bad:?}\n{report}");
}

#[test]
fn ambiences_match_synth_c() {
    let mut report = String::new();
    let mut bad = vec![];
    for (name, room) in [
        ("AMB.DECK", "ROOM.DECK"),
        ("AMB.HOLD", "ROOM.HOLD"),
        ("AMB.CAVE", "ROOM.CAVE"),
    ] {
        let a = reference(name);
        let b = in_room(room, None, Some(name), 12.0);
        // after the 1.2 s fade-in: loudness and spectrum over 10 s
        let (ra, ba) = window(&a, 2.0, 12.0);
        let (rb, bb) = window(&b, 2.0, 12.0);
        report += &format!("{name:10} rms {ra:6.1}/{rb:6.1} dB  bands");
        if (ra - rb).abs() > 2.0 {
            bad.push(name.to_string());
        }
        let top = ba.iter().cloned().fold(f32::MIN, f32::max);
        for k in 0..8 {
            let d = bb[k] - ba[k];
            report += &format!(" {d:+5.1}");
            if ba[k] > top - 24.0 && d.abs() > 4.0 {
                bad.push(format!("{name} band {}", BANDS[k]));
            }
        }
        report += "\n";
    }
    println!("reference/ours, band difference ours−reference in dB\n{report}");
    assert!(bad.is_empty(), "{bad:?}\n{report}");
}
