//! `midi` songs as the circuit plays them with midisidious (D 12.1).

use rlml_audio::{Engine, RATE, parse};
use std::path::PathBuf;

/// A one-track MIDI file at 120 bpm: each note (key, start beat, beats).
fn midi(notes: &[(u8, u32, u32)]) -> Vec<u8> {
    let mut ev: Vec<(u32, [u8; 3])> = vec![];
    for &(k, at, len) in notes {
        ev.push((at * 480, [0x90, k, 100]));
        ev.push(((at + len) * 480, [0x80, k, 0]));
    }
    ev.sort_by_key(|e| e.0);
    let mut track = vec![];
    let mut now = 0;
    for (t, m) in ev {
        let mut d = t - now;
        now = t;
        let mut v = vec![(d & 0x7f) as u8];
        d >>= 7;
        while d > 0 {
            v.push((d & 0x7f) as u8 | 0x80);
            d >>= 7;
        }
        v.reverse();
        track.extend(v);
        track.extend(m);
    }
    track.extend([0, 0xff, 0x2f, 0]);
    let mut f = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    f.extend((track.len() as u32).to_be_bytes());
    f.extend(track);
    f
}

/// A folder with `song.mid` (and its settings, if given) and `src`.
fn game(name: &str, src: &str, cfg: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rlml-music-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("song.mid"),
        midi(&[(60, 0, 1), (64, 1, 1), (67, 2, 2)]),
    )
    .unwrap();
    let cfg_path = dir.join("song.mid.cfg");
    match cfg {
        Some(c) => std::fs::write(&cfg_path, c).unwrap(),
        None => {
            let _ = std::fs::remove_file(&cfg_path);
        }
    }
    let path = dir.join("game.rlml");
    std::fs::write(&path, src).unwrap();
    path
}

fn read(name: &str, src: &str, cfg: Option<&str>) -> parse::Read {
    let r = parse::read_file(&game(name, src, cfg)).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

#[test]
fn a_song_is_read_with_its_settings_and_items() {
    let r = read(
        "read",
        "bus 3\n\nmidi \"song.mid\" as SONG.A loop from 500ms bus 3 gain 80%\n\
         - 1 wave saw volume 0.5\n- song reverb 0.2\n",
        Some("[1]\nwave = sine\nattack = 0.25\n"),
    );
    let s = &r.bank.songs[r.bank.find_song("SONG.A").unwrap()];
    assert_eq!((s.bus, s.looped, s.loop_from), (3, true, 500));
    assert!((s.gain - 0.8).abs() < 1e-6);
    assert_eq!(s.song.length_ms, 2000);
    let i = &s.song.inst[0];
    assert_eq!(
        i.wave,
        midisidious::wave::SAW,
        "the item wins over the file"
    );
    assert_eq!((i.attack, i.volume), (0.25, 0.5));
    assert_eq!(s.song.reverb, 0.2);
}

#[test]
fn errors_name_the_line() {
    let path = game(
        "errors",
        "midi \"song.mid\" as SONG.A\n- 1 cutoff 5\n\nmidi \"none.mid\" as SONG.B\n",
        None,
    );
    let r = parse::read_file(&path).unwrap();
    let text: Vec<&str> = r.errors.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(r.errors.len(), 2, "{text:?}");
    assert_eq!(r.errors[0].line, 2);
    assert!(
        text[0].starts_with("`SONG.A`: [1] cutoff = 5"),
        "{}",
        text[0]
    );
    assert!(text[1].starts_with("`SONG.B` ("), "{}", text[1]);
}

#[test]
fn a_song_renders_and_ends() {
    let r = read("render", "midi \"song.mid\" as SONG.A\n", None);
    let mut e = Engine::new(r.bank, 1);
    let out = e.render_song(0, 10.0);
    let secs = out.len() as f32 / 2.0 / RATE as f32;
    assert!((2.0..4.0).contains(&secs), "{secs}");
    let first = &out[..RATE as usize];
    assert!(rms(first) > 0.005, "{}", rms(first));
    assert!(!e.songs_playing());
}

#[test]
fn the_music_cross_fades_and_loops() {
    let r = read(
        "fade",
        "midi \"song.mid\" as SONG.A loop\n\nmidi \"song.mid\" as SONG.B\n",
        None,
    );
    let mut e = Engine::new(r.bank, 1);
    e.set_music(Some(0), 0, 0);
    let _ = e.render_for(3.0);
    assert_eq!(e.music(), Some(0), "a loop plays on past its end");
    e.set_music(Some(0), RATE, 0);
    assert_eq!(e.music(), Some(0), "the same song goes on unbroken");
    e.set_music(Some(1), RATE, 1000);
    assert_eq!(e.music(), Some(1));
    let _ = e.render_for(0.5);
    assert!(e.songs_playing());
    e.set_music(None, 0, 0);
    assert_eq!(e.music(), None);
    let tail = e.render_for(2.0);
    assert!(rms(&tail[RATE as usize * 2..]) < 1e-3, "{}", rms(&tail));
}

#[test]
fn a_song_ducks_the_effects() {
    let r = read(
        "duck",
        "bus 1\nbus 2\n\nduck 1 under SONG.A to 25% attack 10ms release 10ms\n\n\
         midi \"song.mid\" as SONG.A bus 2\n",
        None,
    );
    let mut e = Engine::new(r.bank, 1);
    let _ = e.render_for(0.1);
    assert_eq!(e.duck_gains()[1], 1.0);
    e.stinger(0, None);
    let _ = e.render_for(0.1);
    assert!((e.duck_gains()[1] - 0.25).abs() < 1e-3);
    // the music comes back with the song's last note, not with its tail
    let length = e.bank().songs[0].song.length_ms as f32 / 1000.0;
    let _ = e.render_for(length - 0.08);
    assert_eq!(e.duck_gains()[1], 1.0);
}

#[test]
fn a_new_bank_keeps_the_song() {
    let r = read("swap", "midi \"song.mid\" as SONG.A loop\n", None);
    let mut e = Engine::new(r.bank, 1);
    e.set_music(Some(0), 0, 0);
    let _ = e.render_for(0.2);
    let r2 = read(
        "swap2",
        "midi \"song.mid\" as SONG.Z\n\nmidi \"song.mid\" as SONG.A loop\n",
        None,
    );
    let n = r2.bank.sfx.len();
    let _ = e.swap_bank(Box::new(r2.bank), vec![None; n]);
    assert_eq!(e.music(), Some(1), "found by its name in the new bank");
    let out = e.render_for(0.5);
    assert!(rms(&out) > 0.003);
}

#[test]
fn a_sound_can_be_the_music() {
    let r = read(
        "sound",
        "sfx MUSIC.HUM loop\n- sine 220hz gain 30%\n\nmidi \"song.mid\" as SONG.A loop\n",
        None,
    );
    let hum = r.bank.find("MUSIC.HUM").unwrap();
    let mut e = Engine::new(r.bank, 1);
    e.set_music(Some(0), 0, 0);
    e.set_music_sound(Some(hum), RATE / 10);
    let _ = e.render_for(0.5);
    assert_eq!(e.music(), None, "the song faded out");
    assert_eq!(e.active(), 1);
    e.set_music_sound(Some(hum), RATE / 10);
    assert_eq!(e.active(), 1, "the same sound goes on");
    e.set_music(Some(0), RATE / 10, 0);
    let _ = e.render_for(0.5);
    assert_eq!((e.music(), e.active()), (Some(0), 0));
}

#[test]
fn the_old_name_of_the_settings_file_still_works_with_a_warning() {
    let src = "midi \"song.mid\" as SONG.A\n";
    let path = game("oldname", src, Some("[song]\nreverb = 0.5\n"));
    let dir = path.parent().unwrap();
    std::fs::rename(dir.join("song.mid.cfg"), dir.join("song.mid.himmeli.cfg")).unwrap();
    let old = parse::read_file(&path).unwrap();
    assert!(old.errors.is_empty(), "{:?}", old.errors);
    assert_eq!(old.warnings.len(), 1, "{:?}", old.warnings);
    assert!(old.warnings[0].text.contains("song.mid.cfg"));
    // the new name wins, without a warning; its settings are really read
    std::fs::write(dir.join("song.mid.cfg"), "[1]\nwave = kazoo\n").unwrap();
    let new = parse::read_file(&path).unwrap();
    assert!(new.warnings.is_empty(), "{:?}", new.warnings);
    assert!(new.errors[0].text.contains("kazoo"), "{:?}", new.errors);
}

/// Reads `src` beside `sung.mid`: four piano notes on channel 1, and the
/// words "laa la lu" (C4 E4 G4, a beat each) on channel 2.
fn sung(name: &str, src: &str) -> parse::Read {
    let path = game(name, src, None);
    std::fs::write(
        path.with_file_name("sung.mid"),
        include_bytes!("fixtures/sung.mid"),
    )
    .unwrap();
    std::fs::write(
        path.with_file_name("choir.mid"),
        include_bytes!("fixtures/choir.mid"),
    )
    .unwrap();
    parse::read_file(&path).unwrap()
}

const VOICE: &str = "voice VOICE.V base nainen\n\n";

/// The left channel.
fn left(x: &[f32]) -> Vec<f32> {
    x.iter().step_by(2).copied().collect()
}

#[test]
fn a_singer_takes_the_melody() {
    let r = sung(
        "sing",
        &format!(
            "{VOICE}midi \"sung.mid\" as SONG.PLAIN\n\n\
             midi \"sung.mid\" as SONG.SUNG\n- sing VOICE.V\n\n\
             midi \"sung.mid\" as SONG.SILENT\n- sing VOICE.V gain 0%\n\n\
             midi \"sung.mid\" as SONG.BOTH\n- sing gain 0% with melody\n- 1 volume 0.5\n"
        ),
    );
    // no voice in RLML nor in the file
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert!(r.errors[0].text.contains("needs a voice"));
    let r = sung(
        "sing",
        &format!(
            "{VOICE}midi \"sung.mid\" as SONG.PLAIN\n\n\
             midi \"sung.mid\" as SONG.SUNG\n- sing VOICE.V\n\n\
             midi \"sung.mid\" as SONG.SILENT\n- sing VOICE.V gain 0%\n\n\
             midi \"sung.mid\" as SONG.BOTH\n- sing VOICE.V gain 0% with melody\n"
        ),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let ons = |i: usize| {
        let song = &r.bank.songs[i].song;
        let on = midisidious::ev::ON;
        song.events.iter().filter(|e| e.kind == on).count()
    };
    assert_eq!([ons(0), ons(1), ons(2), ons(3)], [7, 4, 4, 7]);
    let render = |i| left(&Engine::new(r.bank.clone(), 1).render_song(i, 10.0));
    let (sung, silent) = (render(1), render(2));
    let voice: Vec<f32> = sung.iter().zip(&silent).map(|(a, b)| a - b).collect();
    let second = RATE as usize / 2;
    for beat in 0..3 {
        let level = rms(&voice[beat * second + 4410..(beat + 1) * second - 4410]);
        assert!(level > 0.01, "beat {beat}: {level}");
    }
    assert!(rms(&voice[3 * second + 11_025..4 * second]) < 1e-3);
}

/// The song's position leads the singing: over a loop, and from the middle.
#[test]
fn the_singing_keeps_the_songs_time() {
    let r = sung(
        "sing-loop",
        &format!(
            "{VOICE}midi \"sung.mid\" as SONG.A loop\n- sing VOICE.V\n- 1 volume 0\n- song reverb 0\n"
        ),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r.bank.songs[0].singing.as_ref().unwrap().finish();
    let mut e = Engine::new(r.bank.clone(), 1);
    e.set_music(Some(0), 0, 0);
    let x = left(&e.render_for(4.0));
    // the last note ends on the song's last sample, which plays too
    let song = 2 * RATE as usize + 1;
    let (a, b) = (&x[4410..song - 4410], &x[song + 4410..2 * song - 4410]);
    let d: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    assert!(rms(a) > 0.01);
    assert!(rms(&d) < rms(a) * 0.01, "{} {}", rms(&d), rms(a));
    let mut e = Engine::new(r.bank, 1);
    e.set_music(Some(0), 0, 1000);
    let y = left(&e.render_for(0.5));
    let d: Vec<f32> = y[4410..17_640]
        .iter()
        .zip(&x[RATE as usize + 4410..])
        .map(|(a, b)| a - b)
        .collect();
    assert!(rms(&d) < rms(a) * 0.05, "{}", rms(&d));
    // it stops with the song
    e.set_music(None, 441, 0);
    let _ = e.render_for(0.1);
    assert!(rms(&e.render_for(0.3)) < 1e-4);
}

/// What is not rendered yet is silent, and the singing joins in its place.
#[test]
fn singing_that_is_late_joins_the_song() {
    let r = sung(
        "sing-late",
        &format!(
            "{VOICE}midi \"sung.mid\" as SONG.A loop\n- sing VOICE.V\n- 1 volume 0\n- song reverb 0\n"
        ),
    );
    let singing = r.bank.songs[0].singing.clone().unwrap();
    let mut e = Engine::new(r.bank.clone(), 1);
    e.set_music(Some(0), 0, 0);
    assert!(rms(&e.render_for(0.5)) < 1e-6);
    singing.prepare();
    while !singing.ready() {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(rms(&e.render_for(0.5)) > 0.01);
}

#[test]
fn a_song_without_lyrics_cannot_be_sung() {
    let r = sung(
        "sing-errors",
        &format!(
            "{VOICE}midi \"song.mid\" as SONG.A\n- 1 volume 1\n- sing VOICE.V\n\n\
             midi \"sung.mid\" as SONG.B\n- sing VOICE.NONE\n\n\
             midi \"sung.mid\" as SONG.C\n- sing VOICE.V loudly\n\n\
             midi \"sung.mid\" as SONG.D\n- sing VOICE.V\n- sing VOICE.V\n"
        ),
    );
    let mut e: Vec<(usize, &str)> = r.errors.iter().map(|e| (e.line, &*e.text)).collect();
    e.sort();
    assert_eq!(e.len(), 4, "{e:?}");
    assert_eq!([e[0].0, e[1].0, e[2].0, e[3].0], [5, 8, 11, 15], "{e:?}");
    assert!(
        e[0].1.starts_with("`SONG.A`: nothing to `sing`"),
        "{}",
        e[0].1
    );
    assert_eq!(e[1].1, "`SONG.B`: no voice `VOICE.NONE`");
}

/// `choir.mid`: "Ylempi 1" (the file's own voice `lapsi`) and "Alempi" (a
/// little to the right), two beats each.
#[test]
fn a_choir_sings_another_files_words() {
    let r = sung(
        "choir",
        &format!(
            "{VOICE}midi \"song.mid\" as SONG.A\n- song reverb 0\n- 1 volume 0\n\
             - sing from \"choir.mid\"\n- sing VOICE.V\n- sing \"Ylempi 1\" gain 0%\n\n\
             midi \"song.mid\" as SONG.B\n- song reverb 0\n- 1 volume 0\n\
             - sing VOICE.V from \"choir.mid\" gain 50%\n- sing \"Alempi\" pan -100% gain 200%\n\
             - sing \"Ylempi 1\" VOICE.V gain 0%\n\n\
             midi \"choir.mid\" as SONG.C\n- sing VOICE.V\n- sing \"Alempi\" with melody\n"
        ),
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let songs = &r.bank.songs;
    let ons = |i: usize| {
        let on = midisidious::ev::ON;
        songs[i].song.events.iter().filter(|e| e.kind == on).count()
    };
    // another file's melodies silence nothing; of this file's two, one plays
    assert_eq!([ons(0), ons(1), ons(2)], [3, 3, 2]);
    assert!(
        songs
            .iter()
            .all(|s| s.singing.as_ref().unwrap().singers() == 2)
    );
    let sides = |i| {
        let x = Engine::new(r.bank.clone(), 1).render_song(i, 10.0);
        let right: Vec<f32> = x.iter().skip(1).step_by(2).copied().collect();
        (rms(&left(&x)), rms(&right))
    };
    let (l, r) = sides(0);
    assert!(l > 0.003, "{l}");
    assert!(
        (r / l - 3f32.sqrt()).abs() < 0.05,
        "the file's pan: {l} {r}"
    );
    let (l2, r2) = sides(1);
    assert!(r2 < 1e-6, "{r2}");
    // 0.5 is sqrt(1/2) on the left, -1 is sqrt(2)
    assert!((l2 / l - 2.0).abs() < 0.05, "{l} {l2}");
}

#[test]
fn choir_errors_name_the_singer() {
    let r = sung(
        "choir-errors",
        &format!(
            "{VOICE}midi \"song.mid\" as SONG.A\n- sing from \"choir.mid\"\n- sing \"Basso\" VOICE.V\n\n\
             midi \"song.mid\" as SONG.B\n- sing from \"none.mid\"\n\n\
             midi \"song.mid\" as SONG.C\n- sing from \"choir.mid\"\n\n\
             midi \"choir.mid\" as SONG.D\n- sing \"Alempi\" pan 150%\n\n\
             midi \"choir.mid\" as SONG.E\n- sing \"Alempi\" VOICE.V\n- sing \"Alempi\" VOICE.V\n\n\
             midi \"choir.mid\" as SONG.F\n- sing \"Alempi VOICE.V\n"
        ),
    );
    let text = |song: &str| -> Vec<&str> {
        let all = r.errors.iter().map(|e| e.text.as_str());
        all.filter(|t| t.contains(song)).collect()
    };
    let has = |song: &str, part: &str| {
        let t = text(song);
        assert!(t.len() == 1 && t[0].contains(part), "{t:?}");
    };
    has(
        "SONG.A",
        "no singer `Basso`; the file has `Ylempi 1`, `Alempi`",
    );
    has("SONG.B", "none.mid");
    has("SONG.C", "`Alempi` needs a voice");
    has("SONG.D", "pan is -100%..100%");
    has("SONG.E", "has its `sing` already");
    has("SONG.F", "without its pair");
}

/// `sing from` a sound file: ready singing in the singers' place, at the
/// same level and time.
#[test]
fn a_sound_file_can_be_the_singing() {
    let dir = game("ready", "", None).with_file_name("");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tone.ogg"),
        dir.join("tone.ogg"),
    )
    .unwrap();
    let r = sung(
        "ready",
        &format!("{VOICE}midi \"sung.mid\" as SONG.A\n- song reverb 0\n- sing VOICE.V\n"),
    );
    let (channels, x) = r.bank.songs[0].singing.as_ref().unwrap().samples().unwrap();
    let mut wav = vec![];
    rlml_audio::wav::write(&mut wav, &x, channels as u16).unwrap();
    std::fs::write(dir.join("ready.wav"), wav).unwrap();
    let live = left(&Engine::new(r.bank, 1).render_song(0, 10.0));
    let r = sung(
        "ready",
        "midi \"sung.mid\" as SONG.A\n- song reverb 0\n- sing from \"ready.wav\"\n\n\
         midi \"sung.mid\" as SONG.B\n- sing from \"tone.ogg\" gain 50% with melody\n\n\
         midi \"song.mid\" as SONG.C\n- sing from \"tone.ogg\" pan -100%\n",
    );
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let ready = left(&Engine::new(r.bank.clone(), 1).render_song(0, 10.0));
    let n = live.len().min(ready.len());
    let d: Vec<f32> = live[..n]
        .iter()
        .zip(&ready[..n])
        .map(|(a, b)| a - b)
        .collect();
    assert!(rms(&d) < rms(&live) * 0.01, "{} {}", rms(&d), rms(&live));
    let ons = |i: usize| {
        let on = midisidious::ev::ON;
        let events = &r.bank.songs[i].song.events;
        events.iter().filter(|e| e.kind == on).count()
    };
    assert_eq!([ons(0), ons(1), ons(2)], [4, 7, 3]);
    // a thread decodes it, as it renders the singers
    let singing = r.bank.songs[2].singing.clone().unwrap();
    singing.prepare();
    while !singing.ready() {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(singing.samples().is_none(), "a file already");

    let r = sung(
        "ready",
        &format!(
            "{VOICE}midi \"sung.mid\" as SONG.A\n- sing VOICE.V from \"tone.ogg\"\n\n\
             midi \"sung.mid\" as SONG.B\n- sing from \"game.rlml\"\n"
        ),
    );
    assert_eq!(r.errors.len(), 2, "{:?}", r.errors);
    assert!(r.errors[0].text.contains("its own voices"));
    assert!(r.errors[1].text.contains("not a WAV, OGG Vorbis or MP3"));
}
