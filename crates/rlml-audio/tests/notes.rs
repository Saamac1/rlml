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
