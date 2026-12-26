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
        (
            "- vary \"Drum\" reverb 100%..0%\n",
            "no track \"Drum\"; the tracks are \"Base\", \"Drums\"",
        ),
        (
            "- vary Drums reverb 100%..0%\n",
            "it is `vary \"TRACK\"|all",
        ),
        ("- vary all tempo 90%..100%\n", "it is `vary \"TRACK\"|all"),
        ("- vary all expression 40%..120%\n", "it is 0% to 100%"),
        ("- vary all reverb 40..100\n", "expected a percent"),
        ("- vary \"Drums\" detune 0c..200c\n", "it is -100c to 100c"),
        ("- vary all detune 0c..10c\n", "name a track"),
        ("- vary \"Drums\" low 300hz..5khz\n", "over the whole song"),
        ("- vary all low 10hz..5khz\n", "it is 20hz to 20khz"),
        ("- vary all low 300hz..5khz q 40\n", "it is 0.5 to 10"),
        (
            "- vary all reverb 90%..0%\n- vary all reverb 80%..0%\n",
            "this `vary … reverb` is there already",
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

/// The peak over a beat, once the glide is over.
fn level(vary: &str, tension: f32) -> f32 {
    let src = format!("midi \"a.mid\" as SONG.S loop\nSOUND{vary}");
    let mut e = engine("vary", &src);
    e.set_tension(tension);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    let first = beats(&mut e, 2);
    assert!(
        (first[0] - first[1]).abs() < 0.01,
        "it starts there: {first:?}"
    );
    first[1]
}

#[test]
fn expression_and_a_filter_follow_the_tension() {
    let full = level("", 0.0);
    let near = |a: f32, b: f32| assert!((a / b - 1.0).abs() < 0.03, "{a} {b}");
    let row = "- vary all expression 40%..100%\n";
    near(level(row, 0.0), full * 0.4);
    near(level(row, 50.0), full * 0.7);
    near(level(row, 100.0), full);
    // a track's own row wins, in either order
    let own = "- vary \"Drums\" expression 20%..100%\n";
    near(level(&format!("{row}{own}"), 0.0), full * 0.2);
    near(level(&format!("{own}{row}"), 0.0), full * 0.2);
    // middle C (262 Hz) through a filter that is shut, and one that is open
    let row = "- vary all low 30hz..20khz\n";
    // (what is left is the thump of the notes that start)
    let shut = level(row, 0.0);
    assert!(shut < full * 0.35, "{shut} {full}");
    assert!((level(row, 100.0) / full - 1.0).abs() < 0.3);
}

#[test]
fn the_mood_glides_to_the_tension() {
    let src = "midi \"a.mid\" as SONG.S loop\nSOUND- vary all expression 0%..100%\n";
    let mut e = engine("glide", src);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    assert_eq!(beats(&mut e, 2), [0.0, 0.0]);
    e.set_tension(100.0);
    let up = beats(&mut e, 12);
    assert!(up.windows(2).all(|w| w[1] >= w[0] * 0.95), "{up:?}");
    let full = up[11];
    assert!(up[0] > 0.05 * full && up[0] < 0.4 * full, "{up:?}");
    assert!(up[4] > 0.8 * full, "most of the way in a bar: {up:?}");
}

/// A filter's character is the bank's, unless the row says.
#[test]
fn a_filters_character_comes_from_the_bank() {
    let low = |head: &str, q: &str| {
        let src = format!("midi \"a.mid\" as SONG.S{head}\n- vary all low 300hz..7khz{q}\n");
        let r = read("bank", &src);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let l = r.bank.songs[0].layers.low.unwrap();
        (l.steep, l.q)
    };
    assert_eq!(low(" bank scifi", ""), (true, 3.0));
    assert_eq!(low(" bank chiptune", ""), (true, 3.0));
    let gentle = std::f32::consts::FRAC_1_SQRT_2;
    assert_eq!(low(" bank fantasy", ""), (false, gentle));
    assert_eq!(low("", ""), (false, gentle));
    assert_eq!(low("", " q 2"), (false, 2.0));
    assert_eq!(low(" bank scifi", " q 1.5"), (true, 1.5));
}

/// A part that plays once keeps the mood it was asked for in, though the
/// tension falls with what it is about.
#[test]
fn a_part_that_plays_once_keeps_its_mood() {
    let src = "suite SONG.S\nSOUND- part A \"a.mid\" loop\n- part WON \"long.mid\"\n\
        - vary all expression 10%..100%\n";
    let mut e = engine("once", src);
    e.set_tension(100.0);
    e.set_music(e.bank().find_song("SONG.S"), 0, 0);
    let full = beats(&mut e, 2)[1];
    e.change_music(Change {
        song: e.bank().find_song("SONG.S.WON"),
        ..Change::default()
    });
    e.set_tension(0.0);
    // 12 bars of it, from bar 1's end on
    let won = beats(&mut e, 48);
    assert!(won.iter().all(|p| (p / full - 1.0).abs() < 0.06), "{won:?}");
    let after = beats(&mut e, 14);
    assert!(after[13] < 0.12 * full, "{after:?}");
}
