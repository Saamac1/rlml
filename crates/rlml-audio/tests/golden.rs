//! Golden renders: the circuit's own output, kept to ±1 LSB (i16) on the
//! platform that made them (RLML-aanipiiri, vaihe 2). Bit equality across
//! platforms is not promised. `RLML_BLESS=1` writes the files anew.

use rlml_audio::{Engine, parse, wav};
use std::path::Path;

#[test]
fn golden_renders() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = std::fs::read_to_string(dir.join("../../lib/examples/aaltola/sfx.rlml")).unwrap();
    let bless = std::env::var_os("RLML_BLESS").is_some();
    let mut bad = vec![];
    let r = parse::read(&src, false);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let mut cases: Vec<(String, Vec<f32>)> = r
        .bank
        .sfx
        .iter()
        .enumerate()
        // a loop is kept for 3 s
        .map(|(i, s)| {
            (
                s.name.clone(),
                Engine::new(r.bank.clone(), 1).render_one(i, if s.looped { 3.0 } else { 10.0 }),
            )
        })
        .collect();
    // the reverb: a key in the cave
    let mut e = Engine::new(r.bank.clone(), 1);
    e.set_room(r.bank.find_room("ROOM.CAVE"), 0);
    cases.push((
        "ROOM.CAVE.SFX.KEY".into(),
        e.render_one(r.bank.find("SFX.KEY").unwrap(), 10.0),
    ));
    for (name, out) in cases {
        let mut bytes = vec![];
        wav::write(&mut bytes, &out, 2).unwrap();
        let path = dir.join("tests/golden").join(format!("{name}.wav"));
        if bless {
            std::fs::write(&path, &bytes).unwrap();
            continue;
        }
        let Ok(old) = std::fs::read(&path) else {
            bad.push(format!("{name}: missing (run with RLML_BLESS=1)"));
            continue;
        };
        let (_, _, a) = wav::read(&old).unwrap();
        let (_, _, b) = wav::read(&bytes).unwrap();
        let worst = a
            .iter()
            .zip(&b)
            .map(|(x, y)| ((x - y) * 32768.0).abs())
            .fold(0.0f32, f32::max);
        if a.len() != b.len() || worst > 1.0 {
            bad.push(format!(
                "{name}: {} vs {} samples, worst {worst} LSB",
                a.len(),
                b.len()
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
