//! `note` layers: midisidious's instruments in effects (D 12.3).

use rlml_audio::{Engine, RATE, parse};

fn read(src: &str) -> parse::Read {
    parse::read(src, false)
}

fn render(src: &str, sfx: &str) -> Vec<f32> {
    let r = read(src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let i = r.bank.find(sfx).unwrap();
    Engine::new(r.bank, 1).render_one(i, 10.0)
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

const SRC: &str = "instrument INSTR.CHIME program 10\n- release 0.4 fm_index 2\n\n\
    instrument INSTR.PAD program 1 bank scifi\n\n\
    sfx SFX.OK\n- note INSTR.CHIME C5 vel 100 hold 80ms\n\
    - note INSTR.CHIME G5 vel 90 hold 80ms delay 60ms\n\
    - note GM 10 E6 hold 50ms delay 120ms\n\n\
    sfx SFX.DRUM\n- note DRUMS 38 vel 110\n- note DRUMS.ORCHESTRA 36 delay 100ms\n\n\
    sfx SFX.SINE\n- sine 440hz env 5ms 300ms\n\n\
    sfx SFX.A\n- note GM 1 A4 hold 300ms\n";

#[test]
fn notes_are_read() {
    let r = read(SRC);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let b = &r.bank;
    assert_eq!(b.instruments.len(), 2);
    let ok = &b.sfx[b.find("SFX.OK").unwrap()];
    assert_eq!(ok.layers.len(), 3);
    let keys: Vec<u8> = b.notes.iter().map(|n| n.key).collect();
    assert_eq!(&keys[..3], &[72, 79, 88]);
    let chime = b.instruments[0].instrument;
    assert_eq!(b.notes[0].instrument, chime);
    assert_eq!(chime.release, 0.4);
    assert_eq!(b.notes[3].instrument.wave, midisidious::wave::DRUMS);
}

#[test]
fn a_jingle_plays_and_ends() {
    let out = render(SRC, "SFX.OK");
    let secs = out.len() as f32 / 2.0 / RATE as f32;
    assert!((0.2..3.0).contains(&secs), "{secs}");
    assert!(rms(&out) > 0.005, "{}", rms(&out));
    let drums = render(SRC, "SFX.DRUM");
    assert!(rms(&drums) > 0.005, "{}", rms(&drums));
}

#[test]
fn a_note_is_about_as_loud_as_a_sine() {
    let n = render(SRC, "SFX.A");
    let s = render(SRC, "SFX.SINE");
    let w = RATE as usize / 5;
    let (a, b) = (rms(&n[..w]), rms(&s[..w]));
    eprintln!("note {a} sine {b}");
    assert!((0.25..4.0).contains(&(a / b)), "note {a} sine {b}");
}

#[test]
fn errors_name_the_line() {
    let r = read(
        "sfx SFX.X\n- note INSTR.NONE C4\n- note GM 200 C4\n- note GM 1\n\n\
        instrument INSTR.BAD bank none\n\ninstrument INSTR.CUT\n- cutoff 5\n",
    );
    let t: Vec<String> = r
        .errors
        .iter()
        .map(|e| format!("{}: {}", e.line, e.text))
        .collect();
    assert_eq!(t.len(), 5, "{t:?}");
    assert!(
        t.iter()
            .any(|e| e.starts_with("3: ") && e.contains("program 1–128")),
        "{t:?}"
    );
    assert!(
        t.iter()
            .any(|e| e.starts_with("4: ") && e.contains("needs a key")),
        "{t:?}"
    );
    assert!(
        t.iter()
            .any(|e| e.starts_with("6: ") && e.contains("tuntematon äänipankki none")),
        "{t:?}"
    );
    assert!(
        t.iter()
            .any(|e| e.starts_with("8: ") && e.contains("cutoff = 5")),
        "{t:?}"
    );
    assert!(
        t.iter()
            .any(|e| e.starts_with("2: ") && e.contains("no instrument `INSTR.NONE`")),
        "{t:?}"
    );
}

#[test]
fn a_stopped_note_ends() {
    let r = read("sfx SFX.LONG\n- note GM 49 C4 hold 5s\n");
    let i = r.bank.find("SFX.LONG").unwrap();
    let mut e = Engine::new(r.bank, 1);
    let h = e.play(i, Default::default(), 0).unwrap();
    let _ = e.render_for(0.3);
    e.stop(h, RATE / 10);
    let _ = e.render_for(0.3);
    assert_eq!(e.active(), 0);
}

/// The frequency of a tone from its rising zero crossings.
fn hz(x: &[f32]) -> f32 {
    let l: Vec<f32> = x.iter().step_by(2).copied().collect();
    let up = l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    up as f32 * RATE as f32 / l.len() as f32
}

const SINE: &str = "instrument INSTR.S program 81\n\
    - wave sine filter none detune 0 vibrato 0 sub 0 drive 0 sync 0 ring 0 pwm 0 unison 1\n\
    - fm_index 0 fm_env 0 fm_vel 0 attack 0.002 decay 0.1 sustain 1 release 0.05\n\n";

#[test]
fn a_note_goes_through_the_layers_chain() {
    let src = format!(
        "{SINE}sfx SFX.G\n- note INSTR.S 300hz hold 900ms glide +24st 400ms\n\n\
         sfx SFX.P\n- note INSTR.S 1000hz hold 900ms\n\n\
         sfx SFX.F\n- note INSTR.S 1000hz hold 900ms low 100hz\n\n\
         sfx SFX.E\n- note INSTR.S 1000hz hold 900ms env 2ms 60ms\n\n\
         sfx SFX.T\n- note INSTR.S 69 tune +12st hold 900ms\n"
    );
    let w = RATE as usize * 2;
    let at = |x: &[f32], a: f32, b: f32| -> Vec<f32> {
        x[(w as f32 * a) as usize / 2 * 2..(w as f32 * b) as usize / 2 * 2].to_vec()
    };
    let g = hz(&at(&render(&src, "SFX.G"), 0.5, 0.8));
    assert!((g - 1200.0).abs() < 15.0, "glide {g}");
    let p = render(&src, "SFX.P");
    let h = hz(&at(&p, 0.2, 0.7));
    assert!((h - 1000.0).abs() < 8.0, "a frequency {h}");
    let f = rms(&at(&render(&src, "SFX.F"), 0.2, 0.7)) / rms(&at(&p, 0.2, 0.7));
    assert!(f < 0.05, "the filter leaves {f}");
    let e = render(&src, "SFX.E").len() as f32 / w as f32;
    assert!((0.05..0.12).contains(&e), "the envelope ends it at {e}");
    let t = hz(&at(&render(&src, "SFX.T"), 0.2, 0.7));
    assert!((t - 880.0).abs() < 8.0, "tune {t}");
}

#[test]
fn with_sets_the_instrument_and_ranges_are_drawn() {
    let src = "instrument INSTR.A program 10\n- release 0.2..0.6 fm_index 1\n\n\
        sfx SFX.R\n- note INSTR.A C5..E5 vel 60..120 with fm_index 2..5\n\n\
        sfx SFX.S\n- note GM 11 C5 steps 60ms 0 4 7\n- note DRUMS 36 tune -5st\n";
    let r = read(src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let n = &r.bank.notes[0];
    assert_eq!((n.instrument.fm_index, n.to.fm_index), (2.0, 5.0));
    assert_eq!((n.instrument.release, n.to.release), (0.2, 0.6));
    let i = r.bank.find("SFX.R").unwrap();
    let play = |seed| Engine::new(r.bank.clone(), seed).render_one(i, 5.0);
    assert_eq!(play(1), play(1), "the same seed is the same sound");
    assert_ne!(play(1), play(2), "another play is another sound");
    assert_eq!(r.bank.sfx[r.bank.find("SFX.S").unwrap()].layers.len(), 4);
}

#[test]
fn a_sounds_pitch_keeps_its_intervals() {
    let src = format!(
        "{SINE}sfx SFX.L pitch -6..6st\n- note INSTR.S 400hz hold 500ms pan -100%\n\
         - note INSTR.S 600hz hold 500ms pan 100%\n"
    );
    let r = read(&src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let mut lows = vec![];
    for seed in 1..6 {
        let x = Engine::new(r.bank.clone(), seed).render_one(0, 1.0);
        let x = &x[8000..38000];
        let right: Vec<f32> = x[1..].to_vec();
        let (l, h) = (hz(x), hz(&right));
        assert!((h / l - 1.5).abs() < 0.03, "{l} {h}");
        lows.push(l);
    }
    let (a, b) = lows
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), &x| (a.min(x), b.max(x)));
    assert!(b / a > 1.1, "{lows:?}");
}

#[test]
fn a_layers_reverb_rings_in_a_dry_room() {
    let src = |f: &str| {
        format!("{SINE}sfx SFX.D\n- note INSTR.S 1000hz hold 50ms{f}\n- sine 300hz env 1ms 20ms\n")
    };
    let tail = |f: &str| {
        let r = read(&src(f));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let mut e = Engine::new(r.bank, 1);
        e.play(0, Default::default(), 0);
        let _ = e.render_for(0.3);
        rms(&e.render_for(0.2))
    };
    assert_eq!(tail(""), 0.0);
    let (a, b) = (tail(" reverb 30%"), tail(" reverb 60%"));
    assert!(a > 1e-4 && (b / a - 2.0).abs() < 0.05, "{a} {b}");
}

#[test]
fn a_filtered_note_stays_in_the_centre() {
    let src = format!(
        "{SINE}sfx SFX.C\n- note INSTR.S 900hz hold 300ms band 700hz q 3 sweep 1200hz 200ms\n"
    );
    let x = render(&src, "SFX.C");
    let side = |k: usize| rms(&x.iter().skip(k).step_by(2).copied().collect::<Vec<_>>());
    let (l, r) = (side(0), side(1));
    assert!(l > 0.01 && (l / r - 1.0).abs() < 1e-3, "{l} {r}");
}

#[test]
fn a_note_holds_as_long_as_its_loop() {
    let r = read(&format!("{SINE}sfx AMB.X loop\n- note INSTR.S A3\n"));
    let i = r.bank.find("AMB.X").unwrap();
    let mut e = Engine::new(r.bank, 1);
    e.set_ambience(Some(i), 0);
    let _ = e.render_for(3.0);
    assert!(rms(&e.render_for(0.5)) > 0.05);
}

#[test]
fn note_field_errors() {
    for (row, want) in [
        ("- note GM 1 C4 with fm_index", "pairs"),
        ("- note GM 1 C4 with nonsense 3", "nonsense"),
        ("- note GM 1 C4 with wave saw..sine", "two numbers"),
        ("- note GM 1 C4 vel 0..100", "`vel` is 1–127"),
        ("- note GM 1 C4 pwm 1hz 10%", "with pwm"),
        (
            "- note GM 1 C4\n- sine 100hz env 1ms 9ms fm 2 100%",
            "does not modulate",
        ),
    ] {
        let r = read(&format!("sfx SFX.X\n{row}\n"));
        assert!(
            r.errors.iter().any(|e| e.text.contains(want)),
            "{row}: {:?}",
            r.errors
        );
    }
}

#[test]
fn the_std_sounds_render() {
    let src = include_str!("../../../lib/std/sfx.rlml");
    let r = read(src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    for (i, s) in r.bank.sfx.iter().enumerate() {
        let sec = if s.looped { 6.0 } else { 10.0 };
        let mut e = Engine::new(r.bank.clone(), 3);
        let out = if s.looped {
            e.set_ambience(Some(i), 0);
            e.render_for(sec)
        } else {
            e.render_one(i, sec)
        };
        let peak = out.iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert!(peak > 0.005 && peak < 0.95, "{}: peak {peak}", s.name);
        assert!(
            s.looped || out.len() < RATE as usize * 2 * 9,
            "{} ends",
            s.name
        );
    }
}

/// Midisidious's plucked strings and struck materials in a layer.
#[test]
fn strings_and_materials_play() {
    const S: &str = "instrument INSTR.M program 10\n- noise 0.05\n\n\
        sfx SFX.PLUCK\n- note GM 47 C4 hold 400ms\n\n\
        sfx SFX.LUTE\n- note GM 25 C4 hold 400ms with bank fantasy\n\n\
        sfx SFX.OLD\n- note GM 47 C4 with bank chiptune\n\n\
        sfx SFX.CLASH\n- note INSTR.M D6 with material blade decay 0.8 release 0.8\n\n\
        sfx SFX.CREAK\n- note INSTR.M G5 hold 600ms with material plank decay 0.03 release 0.03 creak 40..60 creak_var 0.8\n";
    let r = read(S);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    use midisidious::{material, wave};
    let waves: Vec<u8> = r.bank.notes.iter().map(|n| n.instrument.wave).collect();
    assert_eq!(
        waves,
        [
            wave::STRING,
            wave::STRING,
            wave::TRIANGLE,
            wave::MODAL,
            wave::MODAL
        ]
    );
    assert_eq!(r.bank.notes[3].instrument.material, material::BLADE);
    for n in ["PLUCK", "LUTE", "OLD", "CLASH", "CREAK"] {
        let out = render(S, &format!("SFX.{n}"));
        assert!(out.iter().all(|x| x.is_finite()));
        assert!(rms(&out) > 0.003, "{n}: {}", rms(&out));
    }
    // the creak lasts as long as its key is held
    let out = render(S, "SFX.CREAK");
    let at = |s: f32| (s * RATE as f32) as usize * 2;
    assert!(rms(&out[at(0.4)..at(0.55)]) > 0.3 * rms(&out[at(0.05)..at(0.2)]));
    assert!(out.len() < at(1.0), "{}", out.len());
    let bad = read("sfx SFX.X\n- note GM 10 C4 with material juusto\n");
    assert_eq!(bad.errors.len(), 1);
}

/// Midisidious's pop and jazz bank and its drum kits in a layer.
#[test]
fn the_popjazz_bank_and_kits_play() {
    const S: &str = "instrument INSTR.KIT drums brush\n\n\
        sfx SFX.PIANO\n- note GM 1 C4 hold 400ms with bank popjazz\n\n\
        sfx SFX.JAZZ\n- note DRUMS.JAZZ 38 vel 110\n\n\
        sfx SFX.BRUSH\n- note INSTR.KIT 38 vel 110\n\n\
        sfx SFX.POP\n- note DRUMS.POP 38 vel 110\n\n\
        sfx SFX.PLAIN\n- note DRUMS 38 vel 110\n";
    let r = read(S);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    use midisidious::kit;
    let kits: Vec<u8> = r.bank.notes[1..].iter().map(|n| n.instrument.kit).collect();
    assert_eq!(kits, [kit::JAZZ, kit::BRUSH, kit::POP, kit::STANDARD]);
    let outs = ["PIANO", "JAZZ", "BRUSH", "POP", "PLAIN"].map(|n| render(S, &format!("SFX.{n}")));
    for (i, a) in outs.iter().enumerate() {
        assert!(a.iter().all(|x| x.is_finite()));
        assert!(rms(a) > 0.001, "{i}: {}", rms(a));
        assert!(outs[..i].iter().all(|b| a != b), "{i} is its own sound");
    }
}
