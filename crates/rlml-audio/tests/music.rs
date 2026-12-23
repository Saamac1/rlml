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
    e.stinger(0);
    let _ = e.render_for(0.1);
    assert!((e.duck_gains()[1] - 0.25).abs() < 1e-3);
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
