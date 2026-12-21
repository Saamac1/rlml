//! Sound files and drawn waves as the circuit plays them (D 12.1, D 12.6).

use rlml_audio::{Engine, RATE, parse, voice::Play};
use std::path::{Path, PathBuf};

/// A folder of its own with the fixtures and `src` as `game.rlml`.
fn game(name: &str, src: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rlml-audio-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for f in std::fs::read_dir(fixtures).unwrap() {
        let f = f.unwrap();
        std::fs::copy(f.path(), dir.join("sounds").join(f.file_name())).unwrap();
    }
    let path = dir.join("game.rlml");
    std::fs::write(&path, src).unwrap();
    path
}

fn read(name: &str, src: &str) -> parse::Read {
    parse::read_file(&game(name, src)).unwrap()
}

/// Plays `sound` for `seconds` and returns the left and right channels.
fn play(r: parse::Read, sound: &str, seconds: f32) -> (Vec<f32>, Vec<f32>) {
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let i = r.bank.find(sound).unwrap();
    let mut e = Engine::new(r.bank, 1);
    e.play(i, Play::default(), 0);
    let out = e.render_for(seconds);
    (
        out.chunks(2).map(|c| c[0]).collect(),
        out.chunks(2).map(|c| c[1]).collect(),
    )
}

/// The pitch, from rising zero crossings between 50 and 350 ms.
fn pitch(x: &[f32]) -> f32 {
    let (a, b) = ((0.05 * RATE as f32) as usize, (0.35 * RATE as f32) as usize);
    let ups: Vec<usize> = (a..b).filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0).collect();
    (ups.len() - 1) as f32 * RATE as f32 / (ups[ups.len() - 1] - ups[0]) as f32
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn every_format_plays_at_its_pitch() {
    let r = read(
        "formats",
        "workdir \"sounds\"\n\
         audio \"tone-24bit-22k.wav\" as SFX.W24\n\
         audio \"tone-8bit.wav\" as SFX.W8\n\
         audio \"tone-32bit.wav\" as SFX.W32\n\
         preload audio \"tone-float-stereo-48k.wav\" as SFX.FLOAT\n\
         audio \"tone.ogg\" as SFX.OGG\n\
         audio \"tone.mp3\" as SFX.MP3\n\
         audio \"tone-mp3-named.wav\" as SFX.NAMED\n",
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let names = [
        "SFX.W24",
        "SFX.W8",
        "SFX.W32",
        "SFX.FLOAT",
        "SFX.OGG",
        "SFX.MP3",
        "SFX.NAMED",
    ];
    let src = "workdir \"sounds\"\n\
         audio \"tone-24bit-22k.wav\" as SFX.W24\n\
         audio \"tone-8bit.wav\" as SFX.W8\n\
         audio \"tone-32bit.wav\" as SFX.W32\n\
         preload audio \"tone-float-stereo-48k.wav\" as SFX.FLOAT\n\
         audio \"tone.ogg\" as SFX.OGG\n\
         audio \"tone.mp3\" as SFX.MP3\n\
         audio \"tone-mp3-named.wav\" as SFX.NAMED\n";
    for name in names {
        let (l, r) = play(read("formats", src), name, 0.45);
        let p = pitch(&l);
        assert!((p - 440.0).abs() < 2.0, "{name}: {p} Hz");
        // ffmpeg's sine is at 1/8 of full scale
        assert!((peak(&l) - 0.125).abs() < 0.02, "{name}: peak {}", peak(&l));
        if name == "SFX.FLOAT" {
            // its right channel is an octave up
            assert!((pitch(&r) - 880.0).abs() < 3.0, "{}", pitch(&r));
        } else {
            assert_eq!(l, r, "{name}: a mono file is in the middle");
        }
    }
}

#[test]
fn a_broken_file_is_a_load_error() {
    let r = read(
        "broken",
        "audio \"sounds/broken.wav\" as SFX.B\naudio \"sounds/none.wav\" as SFX.N\n",
    );
    let text: Vec<&str> = r.errors.iter().map(|e| e.text.as_str()).collect();
    assert!(
        text[0].contains("broken.wav") && text[0].contains("not a WAV, OGG Vorbis or MP3"),
        "{text:?}"
    );
    assert!(text[1].contains("none.wav"), "{text:?}");
}

#[test]
fn a_sample_layer_is_pitched_and_filtered() {
    let src = "audio \"/sounds/tone.ogg\" as SFX.TONE\n\n\
               sfx SFX.UP\n- sample SFX.TONE +12st low 20khz env 1ms 2s gain 50%\n";
    let (l, _) = play(read("layer", src), "SFX.UP", 0.4);
    assert!((pitch(&l) - 880.0).abs() < 4.0, "{}", pitch(&l));
    // twice as fast: the 1 s file ends at 0.5 s
    let (l, _) = play(read("layer", src), "SFX.UP", 0.7);
    assert!(peak(&l[(0.55 * RATE as f32) as usize..]) < 1e-4);
}

#[test]
fn a_loop_returns_to_its_start() {
    let src = "audio \"sounds/tone.mp3\" as AMB.T loop from 200ms to 600ms\n";
    let r = read("loop", src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let i = r.bank.find("AMB.T").unwrap();
    let mut e = Engine::new(r.bank, 1);
    e.set_ambience(Some(i), 0);
    let out = e.render_for(3.0);
    // still playing long after the file's 1 s
    assert!(peak(&out[2 * (2.5 * RATE as f32) as usize..]) > 0.1);
    let bad = read(
        "loop2",
        "audio \"sounds/tone.mp3\" as AMB.T loop from 900ms to 300ms\n",
    );
    assert!(
        bad.errors[0].text.contains("`from` before `to`"),
        "{:?}",
        bad.errors
    );
}

#[test]
fn a_stream_plays_as_it_decodes() {
    let src = "audio \"sounds/tone.ogg\" as MUSIC.T stream\n";
    let r = read("stream", src);
    assert!(
        r.warnings[0].text.contains("short sound"),
        "{:?}",
        r.warnings
    );
    let pcm = r.bank.samples[0].pcm.clone();
    // the thread finishes the short file at once
    for _ in 0..200 {
        if pcm.done() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(pcm.done());
    let (l, _) = play(r, "MUSIC.T", 0.4);
    assert!((pitch(&l) - 440.0).abs() < 2.0);
}

#[test]
fn a_drawn_wave_plays_at_its_pitch() {
    let src = "wave WAVE.TRI\n   ##\n  #  #\n #    #\n#      #\n        #    #\n         #  #\n          ##\n\n\
               sfx SFX.W length 500ms\n- wave WAVE.TRI 220hz gain 50%\n";
    let r = parse::read(src, false);
    let (l, _) = play(r, "SFX.W", 0.45);
    assert!((pitch(&l) - 220.0).abs() < 1.0, "{}", pitch(&l));
    assert!((peak(&l) - 0.5).abs() < 0.1, "{}", peak(&l));
    for (src, want) in [
        ("wave W\n#\n #\n#\n", "gap"),
        ("wave W\n#\n", "2 rows"),
        ("sfx S length 1s\n- wave W.NONE\n", "no wave"),
        ("sfx S length 1s\n- sample SFX.NONE\n", "no `audio` sound"),
    ] {
        let r = parse::read(src, false);
        assert!(
            r.errors.iter().any(|e| e.text.contains(want)),
            "{src}: {:?}",
            r.errors
        );
    }
}
