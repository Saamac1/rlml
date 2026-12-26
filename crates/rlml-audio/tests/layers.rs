//! Layers (D 12.12): tracks that come in with the tension on a beat and go
//! when a phrase has ended, after two calm bars.

use rlml_audio::engine::Change;
use rlml_audio::{Engine, RATE, parse};
use std::path::PathBuf;

/// 4/4 at 120: "Base" on channel 1 does not sound (its volume is 0), so
/// that what is heard is the layers: "Drums" on `drums` plays every beat.
fn tune(bars: u32, drums: u8) -> Vec<u8> {
    let track = |name: &str, ch: u8, volume: u8| {
        let mut t = vec![0, 0xFF, 3, name.len() as u8];
        t.extend(name.as_bytes());
        t.extend([0, 0xB0 | ch, 7, volume]);
        for _ in 0..4 * bars {
            t.extend([0, 0x90 | ch, 60, 100, 0x81, 0x70, 0x80 | ch, 60, 0]);
            t.extend([0x81, 0x70, 0xB0 | ch, 1, 0]);
        }
        t.extend([0, 0xFF, 0x2F, 0]);
        let mut m = b"MTrk".to_vec();
        m.extend((t.len() as u32).to_be_bytes());
        m.extend(t);
        m
    };
    let mut m = b"MThd\0\0\0\x06\0\x01\0\x02\x01\xe0".to_vec();
    m.extend(track("Base", 0, 0));
    m.extend(track("Drums", drums, 100));
    m
}

const SOUND: &str = "- song reverb 0\n- default wave square sustain 1 attack 0 release 0.01\n";

fn read(name: &str, src: &str) -> parse::Read {
    let dir: PathBuf = [env!("CARGO_TARGET_TMPDIR"), "layers", name]
        .iter()
        .collect();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.mid"), tune(2, 1)).unwrap();
    std::fs::write(dir.join("long.mid"), tune(12, 1)).unwrap();
    // the same track on another channel
    std::fs::write(dir.join("b.mid"), tune(1, 4)).unwrap();
    std::fs::write(dir.join("one.mid"), tune(1, 0)).unwrap();
    let path = dir.join("game.rlml");
    std::fs::write(&path, src.replace("SOUND", SOUND)).unwrap();
    parse::read_file(&path).unwrap()
}

fn engine(name: &str, src: &str) -> Engine {
    let r = read(name, src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    Engine::new(r.bank, 1)
}

/// The peak of each beat (half a second) from now on.
fn beats(e: &mut Engine, n: usize) -> Vec<f32> {
    (0..n)
        .map(|_| {
            let x = e.render_for(0.5);
            x.iter().fold(0.0f32, |a, b| a.max(b.abs()))
        })
        .collect()
}

fn heard(e: &mut Engine, n: usize) -> String {
    beats(e, n)
        .iter()
        .map(|p| if *p > 0.01 { '#' } else { '.' })
        .collect()
}

const SUITE: &str = "suite SONG.S\nSOUND- part A \"a.mid\" \"b.mid\" loop\n\
    - part B \"b.mid\" loop\n- layer \"Drums\" from 50%\n";

#[test]
fn a_layer_comes_on_the_beat_and_goes_between_phrases() {
    for (name, src, after) in [
        // bars 3 (b), 4 and 5 (a): the next file starts with bar 6
        ("suite", SUITE, "############...."),
        // a song that loops goes on just the same
        (
            "midi",
            "midi \"a.mid\" as SONG.S loop\nSOUND- layer \"Drums\" from 50%\n",
            "########........",
        ),
        // the song's own phrase: at the first bar after two calm ones
        ("one", &format!("{SUITE}- phrase 1\n"), "########........"),
        // four bars by default, up to bar 5 here
        (
            "four",
            "midi \"long.mid\" as SONG.S\nSOUND- layer \"Drums\" from 50%\n",
            "########........",
        ),
        (
            "three",
            "midi \"long.mid\" as SONG.S\nSOUND- layer \"Drums\" from 50%\n- phrase 3\n",
            "################",
        ),
        (
            "five",
            "midi \"long.mid\" as SONG.S\nSOUND- phrase 5\n- layer \"Drums\" from 50%\n",
            "############....",
        ),
    ] {
        let mut e = engine(name, src);
        e.set_music(e.bank().find_song("SONG.S"), 0, 0);
        assert_eq!(heard(&mut e, 5), ".....", "{name}");
        // asked for in the middle of beat 6: from beat 7 on
        e.render_for(0.25);
        e.set_tension(50.0);
        let x = e.render_for(0.25);
        assert!(x.iter().all(|x| *x == 0.0), "{name}: not before the beat");
        assert_eq!(heard(&mut e, 2), "##", "{name}");
        // bars 3 and 4 are calm
        e.set_tension(49.0);
        assert_eq!(heard(&mut e, 16), after, "{name}");
    }
}

#[test]
fn a_part_starts_with_its_layers() {
    let mut e = engine("part", SUITE);
    e.set_tension(80.0);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    assert_eq!(heard(&mut e, 2), "##");
    // the layer goes on over a change of part, where it is another channel
    let to = e.bank().find_song("SONG.S.B");
    e.change_music(Change {
        song: to,
        state: true,
        ..Change::default()
    });
    assert_eq!(heard(&mut e, 6), "######");
    assert_eq!(e.music(), to);
    // another song starts by the tension there is now
    let mut e = engine("part", SUITE);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    e.set_tension(80.0);
    e.render_for(1.0);
    e.set_tension(0.0);
    e.set_music(None, 0, 0);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    assert_eq!(heard(&mut e, 4), "....");
}

/// It starts at its full level on the beat itself, with no gap or click.
#[test]
fn a_layer_starts_with_the_beat() {
    let mut e = engine("onset", SUITE);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    e.render_for(0.3);
    e.set_tension(100.0);
    let x = e.render_for(0.4);
    let first = x.iter().position(|x| x.abs() > 1e-4).unwrap() / 2;
    let beat = RATE as usize / 5;
    assert!((beat..beat + 100).contains(&first), "{first} {beat}");
}

#[test]
fn a_song_alone_has_all_its_layers() {
    let mut e = engine("alone", SUITE);
    e.set_tension(100.0);
    let i = e.bank().find_song("SONG.S").unwrap();
    let x = e.render_song(i, 60.0);
    assert!(x.iter().any(|x| x.abs() > 0.01));
}

#[test]
fn errors() {
    for (items, part) in [
        (
            "- layer \"Drum\" from 50%\n",
            "no track \"Drum\"; the tracks are \"Base\", \"Drums\"",
        ),
        (
            "- layer Drums from 50%\n",
            "a layer is `layer \"TRACK\" from P%`",
        ),
        ("- layer \"Drums\" from 50\n", "it is 1% to 100%"),
        ("- layer \"Drums\" from 0%\n", "it is 1% to 100%"),
        ("- layer \"Drums\" from 101%\n", "it is 1% to 100%"),
        (
            "- layer \"Drums\" from 50%\n- layer \"Drums\" from 60%\n",
            "`layer \"Drums\"` is there already",
        ),
        ("- phrase 0\n", "a phrase is `phrase N`, 1 to 64 bars"),
        ("- phrase 65\n", "a phrase is `phrase N`, 1 to 64 bars"),
        ("- phrase four\n", "a phrase is `phrase N`, 1 to 64 bars"),
        ("- phrase\n", "a phrase is `phrase N`, 1 to 64 bars"),
    ] {
        for head in [
            "midi \"a.mid\" as SONG.S\n",
            "suite SONG.S\n- part A \"a.mid\" \"b.mid\" loop\n",
        ] {
            let r = read("errors", &format!("{head}{items}"));
            let e: Vec<&str> = r.errors.iter().map(|n| &n.text[..]).collect();
            assert!(e.len() == 1 && e[0].contains(part), "{head}{items}{e:?}");
        }
    }
    // two tracks on one channel, with two limits
    let r = read(
        "one",
        "midi \"one.mid\" as SONG.S\n- layer \"Base\" from 30%\n- layer \"Drums\" from 50%\n",
    );
    assert!(
        r.errors.len() == 1
            && r.errors[0].text.contains("share channel 1")
            && r.errors[0].line == 3,
        "{:?}",
        r.errors
    );
}

/// A layer's last note rings to its end over the change, and no new one
/// begins.
#[test]
fn the_last_note_rings_out() {
    let src = "midi \"a.mid\" as SONG.S loop\n- song reverb 0\n\
        - default wave square sustain 1 attack 0 release 0.4\n- layer \"Drums\" from 50%\n";
    let mut on = engine("ring", src);
    let mut off = engine("ring", src);
    for e in [&mut on, &mut off] {
        e.set_tension(60.0);
        e.set_music(e.bank().find_song("SONG.S"), 0, 0);
        e.render_for(3.9);
    }
    // calm from bar 3 on: the phrase ends at 8 s, and its last note, let go
    // at 7.75 s, sounds until 8.15 s
    off.set_tension(0.0);
    assert!(
        on.render_for(4.1) == off.render_for(4.1),
        "it plays its phrase"
    );
    let peak = |x: Vec<f32>| x.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let ring = peak(off.render_for(0.1));
    assert!(
        ring > 0.001 && ring < peak(on.render_for(0.1)) / 2.0,
        "{ring}"
    );
    off.render_for(0.1);
    assert_eq!(peak(off.render_for(1.0)), 0.0);
}
