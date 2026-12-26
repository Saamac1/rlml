//! Reactive music (D 12.12): a suite's parts change on the bar line, to the
//! sample.

use rlml_audio::engine::Change;
use rlml_audio::suite::At;
use rlml_audio::{Engine, RATE, parse};
use std::path::PathBuf;

/// A MIDI file of `bars` bars of `n`/4 at `bpm`: a short note `key` on each
/// beat, after `pickup` quarters marked with `start`.
fn tune(bpm: f64, n: u8, bars: u32, key: u8, pickup: u32) -> Vec<u8> {
    let us = (60e6 / bpm).round() as u32;
    let mut t = vec![0, 0xFF, 0x58, 4, n, 2, 24, 8, 0, 0xFF, 0x51, 3];
    t.extend(&us.to_be_bytes()[1..]);
    for beat in 0..pickup + n as u32 * bars {
        if pickup > 0 && beat == pickup {
            t.extend(b"\x00\xFF\x06\x05start");
        }
        // 120 of 480 ticks on, 360 off
        t.extend([0, 0x90, key, 100, 120, 0x80, key, 0]);
        t.extend([0x82, 0x68, 0xB0, 1, 0]);
    }
    t.extend([0, 0xFF, 0x2F, 0]);
    let mut m = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    m.extend((t.len() as u32).to_be_bytes());
    m.extend(t);
    m
}

const CAVE: &str = "suite SONG.CAVE\n\
    - song reverb 0\n- default wave square sustain 0.5 attack 0.001 release 0.02\n\
    - part CALM \"calm.mid\" loop\n\
    - part RISE \"rise.mid\" then FIGHT\n\
    - part FIGHT \"fight.mid\" \"fight2.mid\" loop\n\
    - part WON \"won.mid\"\n\
    - CALM to FIGHT via RISE\n\
    - FIGHT to CALM at end\n\n\
    midi \"town.mid\" as SONG.TOWN loop\n- song reverb 0\n\n\
    midi \"calm.mid\" as SONG.PLAIN\n- song reverb 0\n";

/// calm: 2 bars of 4/4 at 120 (4 s); rise: a bar of 3/4 at 180 (1 s);
/// fight: a bar of 4/4 at 160 (1.5 s) and fight2 the same; won: a bar of
/// 4/4 at 120 (2 s); town: 4 bars of 4/4 at 120 (8 s).
fn read(name: &str, src: &str) -> parse::Read {
    let dir: PathBuf = [env!("CARGO_TARGET_TMPDIR"), "suite", name]
        .iter()
        .collect();
    std::fs::create_dir_all(&dir).unwrap();
    for (f, m) in [
        ("calm.mid", tune(120.0, 4, 2, 60, 0)),
        ("rise.mid", tune(180.0, 3, 1, 62, 0)),
        ("fight.mid", tune(160.0, 4, 1, 64, 0)),
        ("fight2.mid", tune(160.0, 4, 1, 65, 0)),
        ("won.mid", tune(120.0, 4, 1, 67, 0)),
        ("town.mid", tune(120.0, 4, 4, 48, 0)),
        ("odd.mid", tune(287.0, 1, 1, 60, 0)),
        // two bars of 4/4 at 120, a note on each beat
        ("fill.mid", tune(120.0, 4, 2, 84, 0)),
        ("pickup.mid", tune(120.0, 4, 1, 72, 1)),
    ] {
        std::fs::write(dir.join(f), m).unwrap();
    }
    // notes too quiet to count
    for (f, bars) in [("rest.mid", 2), ("rest4.mid", 4)] {
        let mut m = tune(120.0, 4, bars, 60, 0);
        for k in 0..m.len() - 3 {
            if m[k] == 0x90 && m[k + 1] == 60 {
                m[k + 2] = 1;
            }
        }
        std::fs::write(dir.join(f), m).unwrap();
    }
    let path = dir.join("game.rlml");
    std::fs::write(&path, src).unwrap();
    parse::read_file(&path).unwrap()
}

struct Test {
    e: Engine,
    /// The files that started: the part, the file and the clock.
    log: Vec<(String, usize, u64)>,
}

impl Test {
    fn new(name: &str, src: &str) -> Test {
        let r = read(name, src);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        Test {
            e: Engine::new(r.bank, 1),
            log: vec![],
        }
    }

    /// Renders to `sec` on the clock, in blocks of a device.
    fn to(&mut self, sec: f64) -> Vec<f32> {
        let mut out = vec![];
        let end = (sec * RATE as f64) as u64;
        while self.e.clock() < end {
            let n = (end - self.e.clock()).min(61) as usize;
            let mut b = vec![0.0; n * 2];
            self.e.render(&mut b);
            out.extend(b);
            if let Some((i, file, at)) = self.e.playing_file()
                && self.log.last().is_none_or(|l| l.2 != at)
            {
                let name = self.e.bank().songs[i].name.clone();
                self.log.push((name, file, at));
            }
        }
        out
    }

    fn ask(&mut self, song: &str, at: Option<At>, state: bool) {
        let i = self.e.bank().find_song(song).unwrap();
        self.e.change_music(Change {
            song: Some(i),
            at,
            state,
            ..Change::default()
        });
    }

    fn state(&mut self, song: &str) {
        self.ask(song, None, true);
    }

    /// The last part of each name, the file and the time in seconds.
    fn log(&self) -> Vec<(&str, usize, f64)> {
        let sec = |c: u64| (c as f64 / RATE as f64 * 1e4).round() / 1e4;
        self.log
            .iter()
            .map(|(n, f, c)| (n.rsplit('.').next().unwrap(), *f, sec(*c)))
            .collect()
    }
}

#[test]
fn a_part_changes_at_the_next_bar_by_the_suites_rules() {
    let mut t = Test::new("change", CAVE);
    t.state("SONG.CAVE");
    t.to(4.7);
    t.state("SONG.CAVE.FIGHT");
    // asking again, as a query does every turn, changes nothing
    t.to(5.0);
    t.state("SONG.CAVE.FIGHT");
    // via RISE at the bar at 6 s, then the two files of FIGHT in turn
    t.to(11.0);
    t.state("SONG.CAVE.FIGHT");
    t.state("SONG.CAVE");
    // `at end` is the end of the file that plays
    t.to(14.0);
    assert_eq!(
        t.log(),
        [
            ("CALM", 0, 0.0),
            ("CALM", 0, 4.0),
            ("RISE", 0, 6.0),
            ("FIGHT", 0, 7.0),
            ("FIGHT", 1, 8.5),
            ("FIGHT", 0, 10.0),
            ("CALM", 0, 11.5),
        ]
    );
}

#[test]
fn the_logic_may_say_where() {
    for (at, sec) in [
        (At::Now, 1.1),
        (At::Beat, 1.5),
        (At::Bar, 2.0),
        (At::End, 4.0),
    ] {
        let mut t = Test::new("where", CAVE);
        t.state("SONG.CAVE");
        t.to(1.1);
        t.ask("SONG.CAVE.WON", Some(at), false);
        t.to(4.5);
        assert_eq!(t.log()[1], ("WON", 0, sec), "{at:?}");
    }
}

#[test]
fn a_change_that_waits_is_called_off_or_replaced() {
    let mut t = Test::new("off", CAVE);
    t.state("SONG.CAVE");
    t.to(0.5);
    t.state("SONG.CAVE.FIGHT");
    t.to(1.0);
    t.state("SONG.CAVE");
    t.to(4.5);
    assert_eq!(t.log(), [("CALM", 0, 0.0), ("CALM", 0, 4.0)]);
    t.state("SONG.CAVE.FIGHT");
    t.ask("SONG.CAVE.WON", None, false);
    t.to(6.5);
    assert_eq!(t.log().last(), Some(&("WON", 0, 6.0)));
    // on the way through RISE the fight is over: out of it at its bar
    let mut t = Test::new("off", CAVE);
    t.state("SONG.CAVE");
    t.to(0.5);
    t.state("SONG.CAVE.FIGHT");
    t.to(2.5);
    t.state("SONG.CAVE");
    t.to(3.5);
    assert_eq!(
        t.log(),
        [("CALM", 0, 0.0), ("RISE", 0, 2.0), ("CALM", 0, 3.0)]
    );
}

#[test]
fn a_part_that_plays_once_gives_the_music_back() {
    let mut t = Test::new("once", CAVE);
    t.state("SONG.CAVE.FIGHT");
    t.to(1.0);
    t.ask("SONG.CAVE.WON", None, false);
    // the fight is over in the game too: that waits for the fanfare
    t.state("SONG.CAVE");
    t.to(5.0);
    assert_eq!(
        t.log(),
        [("FIGHT", 0, 0.0), ("WON", 0, 1.5), ("CALM", 0, 3.5)]
    );
    // back to another song
    let mut t = Test::new("once", CAVE);
    t.state("SONG.TOWN");
    t.to(1.0);
    t.ask("SONG.CAVE.WON", Some(At::Bar), false);
    t.to(3.0);
    assert_eq!(t.log(), [("WON", 0, 2.0)]);
    t.to(4.5);
    let on = t.e.music().map(|i| t.e.bank().songs[i].name.clone());
    assert_eq!(on.as_deref(), Some("SONG.TOWN"));
    // the logic can end it: `music(none)`
    let mut t = Test::new("once", CAVE);
    t.state("SONG.CAVE");
    t.ask("SONG.CAVE.WON", Some(At::Now), false);
    t.to(0.3);
    t.ask("SONG.CAVE", Some(At::Now), false);
    t.to(0.6);
    assert_eq!(t.log().last(), Some(&("CALM", 0, 0.3)));
    // chosen by the state it ends in silence, as a song that does not loop
    let mut t = Test::new("once", CAVE);
    t.state("SONG.CAVE.WON");
    t.to(4.0);
    assert_eq!(t.e.music(), None);
    assert!(!t.e.songs_playing());
}

/// Files whose bars are not whole samples, nor whole milliseconds.
#[test]
fn a_loop_keeps_its_time() {
    let src = "suite SONG.A\n- song reverb 0\n- part A \"odd.mid\" loop\n";
    let mut t = Test::new("loop", src);
    t.state("SONG.A");
    t.to(60.0);
    let bar = (60.0 / 287.0 * RATE as f64).round() as u64;
    assert!(t.log.len() > 280);
    for (k, l) in t.log.iter().enumerate() {
        assert_eq!(l.2, k as u64 * bar);
    }
}

#[test]
fn the_new_file_sounds_from_the_bar_line_on() {
    let mut t = Test::new("sound", CAVE);
    t.state("SONG.CAVE");
    t.to(1.9);
    t.ask("SONG.CAVE.WON", None, false);
    let x = t.to(2.6);
    let left: Vec<f32> = x.iter().step_by(2).copied().collect();
    let line = (0.1 * RATE as f64) as usize;
    let peak = |a: usize, b: usize| left[a..b].iter().fold(0.0f32, |m, x| m.max(x.abs()));
    // the beat before is over; the limiter looks ahead less than 5 ms
    assert!(
        peak(line - 2000, line) < 1e-3,
        "{}",
        peak(line - 2000, line)
    );
    assert!(peak(line, line + 600) > 0.01);
}

#[test]
fn a_pickup_sounds_over_the_bar_before() {
    let src = "suite SONG.A\n- song reverb 0\n- part A \"calm.mid\" loop\n\
               - part B \"pickup.mid\" loop\n";
    let mut t = Test::new("pickup", src);
    t.state("SONG.A");
    t.to(0.7);
    t.state("SONG.A.B");
    // the file starts a quarter before the bar at 2 s, and again before 4 s
    t.to(4.2);
    assert_eq!(t.log(), [("A", 0, 0.0), ("B", 0, 1.5), ("B", 0, 3.5)]);
    // too late for the pickup: the rest of it
    t.state("SONG.A");
    t.to(7.8);
    t.state("SONG.A.B");
    t.to(8.1);
    assert_eq!(t.log().last(), Some(&("B", 0, 7.8)));
    t.to(9.6);
    assert_eq!(t.log().last(), Some(&("B", 0, 9.5)), "its bar began at 8 s");
}

#[test]
fn plain_songs_can_wait_for_the_bar_too() {
    let mut t = Test::new("plain", CAVE);
    t.state("SONG.TOWN");
    t.to(0.3);
    t.ask("SONG.PLAIN", Some(At::Bar), false);
    let on = |t: &Test| t.e.music().map(|i| t.e.bank().songs[i].name.clone());
    t.to(1.99);
    assert_eq!(on(&t).as_deref(), Some("SONG.TOWN"));
    t.to(2.01);
    assert_eq!(on(&t).as_deref(), Some("SONG.PLAIN"));
}

#[test]
fn an_echo_follows_the_music() {
    let mut t = Test::new("echo", CAVE);
    assert_eq!(t.e.tempo(), 120.0);
    t.state("SONG.CAVE.FIGHT");
    t.to(0.1);
    assert_eq!(t.e.tempo().round(), 160.0);
    t.ask("SONG.CAVE.WON", Some(At::Now), false);
    t.to(0.2);
    assert_eq!(t.e.tempo(), 120.0);
}

/// `f5` with an edited suite: the music goes on, and its parts are found by
/// name.
#[test]
fn a_new_bank_goes_on_with_the_suite() {
    let mut t = Test::new("swap", CAVE);
    t.state("SONG.CAVE");
    t.to(0.5);
    t.state("SONG.CAVE.FIGHT");
    let more = CAVE.replace("- part CALM", "- part FIRST \"won.mid\"\n- part CALM");
    let b = read("swap2", &format!("midi \"town.mid\" as SONG.NEW\n\n{more}")).bank;
    let last = vec![None; b.sfx.len()];
    t.e.swap_bank(Box::new(b), last);
    t.to(3.5);
    assert_eq!(
        t.log(),
        [("CALM", 0, 0.0), ("RISE", 0, 2.0), ("FIGHT", 0, 3.0)]
    );
    // a suite that is gone fades out
    let b = read("swap3", "midi \"town.mid\" as SONG.TOWN\n").bank;
    t.e.swap_bank(Box::new(b), vec![]);
    t.to(5.0);
    assert!(!t.e.songs_playing());
}

#[test]
fn a_part_renders_its_files_once() {
    let r = read("render", CAVE);
    let i = r.bank.find_song("SONG.CAVE.FIGHT").unwrap();
    let x = Engine::new(r.bank, 1).render_song(i, 600.0);
    let sec = x.len() as f64 / 2.0 / RATE as f64;
    assert!((3.0..3.5).contains(&sec), "{sec}");
}

#[test]
fn a_duck_hears_the_suite_and_the_part() {
    let src = format!(
        "bus 1 volume 100%\n\nduck 1 under SONG.CAVE to 50%\n\nduck 1 under SONG.CAVE.WON to 50%\n\n{CAVE}"
    );
    let r = read("duck", &src);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
}

#[test]
fn a_fill_leads_to_the_bar() {
    // CALM is silent, so that what is heard first is the fill
    let src = "suite SONG.S\n- song reverb 0\n- 1 wave square sustain 1 attack 0 release 0.01\n\
        - part CALM \"rest.mid\" loop\n- part FIGHT \"rest.mid\" loop\n\
        - part LIFT \"fill.mid\"\n- CALM to FIGHT fill LIFT\n";
    // which beats (0.5 s) sound, over 8 s
    let heard = |asked: f64, back: Option<f64>, src: &str| {
        let mut t = Test::new("fill", src);
        t.state("SONG.S");
        let mut x = t.to(asked);
        t.state("SONG.S.FIGHT");
        if let Some(b) = back {
            x.extend(t.to(b));
            t.state("SONG.S.CALM");
        }
        x.extend(t.to(8.0));
        let beat = RATE as usize; // half a second of both channels
        let s: String = x
            .chunks(beat)
            .map(|b| match b.iter().any(|x| x.abs() > 0.01) {
                true => '#',
                false => '.',
            })
            .collect();
        (s, t.log().iter().find(|l| l.0 == "FIGHT").map(|l| l.2))
    };
    // in beat 2 of bar 2: beats 3 and 4, and the change at the bar line
    let (s, at) = heard(2.6, None, src);
    assert_eq!((&s[..], at), ("......##........", Some(4.0)));
    // on the bar line itself there is no wait
    let (s, at) = heard(2.0, None, src);
    assert_eq!((&s[..], at), ("................", Some(2.0)));
    // just after it: beats 2, 3 and 4
    let (s, at) = heard(2.1, None, src);
    assert_eq!((&s[..], at), (".....###........", Some(4.0)));
    // in the last beat there is no beat left for it
    let (s, at) = heard(3.6, None, src);
    assert_eq!((&s[..], at), ("................", Some(4.0)));
    // called off, it stops
    let (s, at) = heard(2.1, Some(2.9), src);
    assert_eq!((&s[..], at), (".....#..........", None));
    // `at end`: the whole fill before the end of the file (bars 3 and 4)
    let src = src
        .replace("CALM \"rest.mid\"", "CALM \"rest4.mid\"")
        .replace("fill LIFT", "fill LIFT at end");
    let (s, at) = heard(0.7, None, &src);
    assert_eq!((&s[..], at), ("........########", None), "at 8 s");
}

#[test]
fn errors() {
    let e = |src: &str| -> Vec<(usize, String)> {
        let r = read("errors", src);
        r.errors.into_iter().map(|e| (e.line, e.text)).collect()
    };
    let one = |src: &str, line: usize, text: &str| {
        let e = e(src);
        assert!(
            e.len() == 1 && e[0].0 == line && e[0].1.contains(text),
            "{src}: {e:?}"
        );
    };
    one("suite SONG.A\n", 1, "needs a `part`");
    one("suite SONG.A loop\n", 1, "unknown field `loop`");
    let a = "suite SONG.A\n- part A \"calm.mid\" loop\n";
    one(&format!("{a}- part B\n"), 3, "needs a \"FILE\"");
    one(
        &format!("{a}- part A \"won.mid\"\n"),
        3,
        "in the suite already",
    );
    one(
        &format!("{a}- part B \"won.mid\" loop then A\n"),
        3,
        "not both",
    );
    one(
        &format!("{a}- part B \"won.mid\" then C\n"),
        3,
        "no part `C`; the suite has `A`, `B`",
    );
    one(&format!("{a}- part B \"none.mid\"\n"), 3, "none.mid");
    one(&format!("{a}- A to C\n"), 3, "no part `C`");
    one(&format!("{a}- A to A via X\n"), 3, "no part `X`");
    one(&format!("{a}- A to A fill X\n"), 3, "no part `X`");
    one(&format!("{a}- A to A fill A via A\n"), 3, "not both");
    one(&format!("{a}- A to A fill A at beat\n"), 3, "`at bar`");
    one(
        &format!("{a}- part B \"rise.mid\"\n- A to B fill B\n"),
        4,
        "the fill rise is at 180 bpm and calm at 120",
    );
    one(
        &format!("{a}- A to A at once\n"),
        3,
        "`now`, `beat`, `bar` or `end`",
    );
    let b = "suite SONG.A\n- 1 wave none\n- part A \"calm.mid\" \"won.mid\"\n";
    one(b, 2, "wave = none");
    one(&format!("{a}- sing VOICE.X\n"), 3, "does not `sing` yet");
    one(&format!("{a}- fit SONG.X\n"), 3, "for a stinger");
    let m = "midi \"calm.mid\" as SONG.M\n";
    one(
        &format!("{m}- fit SONG.X\n"),
        2,
        "`fit SONG.X`: no such song",
    );
    one(&format!("{m}- fit\n"), 2, "it is `fit SONG");
    one(
        &format!("{m}- fit SONG.M except \"X\"\n"),
        2,
        "no track \"X\"",
    );
}

/// The game's state may choose a part that plays once, such as the music of
/// a death: silence follows, until the state chooses another.
#[test]
fn the_state_chooses_a_part_that_plays_once() {
    let mut t = Test::new("state-once", CAVE);
    t.state("SONG.CAVE");
    t.to(1.0);
    t.state("SONG.CAVE.WON");
    t.to(3.0);
    t.state("SONG.CAVE.WON");
    t.to(5.0);
    let quiet = t.to(8.0);
    assert!(quiet.iter().all(|x| x.abs() < 1e-3));
    t.state("SONG.CAVE");
    t.to(9.0);
    assert_eq!(
        t.log(),
        [("CALM", 0, 0.0), ("WON", 0, 2.0), ("CALM", 0, 8.0)]
    );
}

/// A stinger waits for a beat, a bar or the end of the file, to the sample,
/// and plays at once with no music.
#[test]
fn a_stinger_lands_on_the_beat() {
    // the music is too quiet to count, the stinger's first note is not
    let src = "suite SONG.S\n- song reverb 0\n- 1 wave square sustain 1 attack 0 release 0.01\n\
        - part A \"rest.mid\" loop\n- part B \"rest4.mid\" loop\n\n\
        midi \"won.mid\" as SONG.HIT\n- song reverb 0\n\
        - 1 wave square sustain 1 attack 0 release 0.01\n\n\
        midi \"pickup.mid\" as SONG.UP\n- song reverb 0\n\
        - 1 wave square sustain 1 attack 0 release 0.01\n";
    let first = |music: bool, asks: &[(f64, &str, Option<At>)]| {
        let mut t = Test::new("sting", src);
        if music {
            t.state("SONG.S");
        }
        let mut x = vec![];
        for (when, song, at) in asks {
            x.extend(t.to(*when));
            let i = t.e.bank().find_song(song).unwrap();
            t.e.stinger(i, *at);
        }
        x.extend(t.to(8.0));
        let k = x.iter().position(|x| x.abs() > 0.02).unwrap() / 2;
        k as f64 / RATE as f64
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.002, "{a} {b}");
    let hit = "SONG.HIT";
    near(first(true, &[(0.7, hit, None)]), 0.7);
    near(first(true, &[(0.7, hit, Some(At::Now))]), 0.7);
    near(first(true, &[(0.7, hit, Some(At::Beat))]), 1.0);
    near(first(true, &[(0.7, hit, Some(At::Bar))]), 2.0);
    near(first(true, &[(0.7, hit, Some(At::End))]), 4.0);
    near(first(false, &[(0.7, hit, Some(At::Bar))]), 0.7);
    // the later one takes the place of one that waits
    let two = [(0.7, hit, Some(At::Bar)), (2.2, hit, Some(At::Bar))];
    near(first(true, &two[..1]), 2.0);
    let two = [(0.2, hit, Some(At::End)), (0.7, hit, Some(At::Bar))];
    near(first(true, &two), 2.0);
    // its pickup (0.5 s) comes before the bar
    near(first(true, &[(0.7, "SONG.UP", Some(At::Bar))]), 1.5);
}

/// `- fit SONG`: the stinger's note is the nearest in the music's harmony
/// where it lands.
#[test]
fn a_stinger_takes_its_note_from_the_harmony() {
    // the music is silent on its bus; it plays C and then E
    let src = "bus 2 volume 0%\n\nsuite SONG.S bus 2\n- song reverb 0\n\
        - part A \"calm.mid\" loop\n- part B \"fight.mid\" loop\n\n\
        midi \"won.mid\" as SONG.HIT\n- song reverb 0\n- fit SONG.S\n\
        - 1 wave triangle sustain 1 attack 0 release 0.01\n";
    // the pitch (Hz) of a stinger, whose own note is G4
    let pitch = |part: Option<&str>, at: Option<At>| {
        let mut t = Test::new("fit", src);
        if let Some(p) = part {
            t.state(p);
        }
        t.to(0.2);
        let i = t.e.bank().find_song("SONG.HIT").unwrap();
        t.e.stinger(i, at);
        let x = t.to(1.0);
        let l: Vec<f32> = x.iter().step_by(2).copied().collect();
        let on = l.iter().position(|x| x.abs() > 0.02).unwrap() + 400;
        let part = &l[on..on + RATE as usize / 20];
        let ups = part.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0);
        ups.count() as f32 * 20.0
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 25.0, "{a} {b}");
    near(pitch(None, None), 392.0);
    near(pitch(Some("SONG.S.A"), Some(At::Beat)), 523.3);
    near(pitch(Some("SONG.S.A"), None), 523.3);
    near(pitch(Some("SONG.S.B"), Some(At::Beat)), 329.6);
}
