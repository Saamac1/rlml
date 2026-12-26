//! `rlml audio`: renders one sound, or a loop as the ambience, optionally
//! in a room, to a WAV or OGG file without an audio device, or with `--play`
//! through the device (RLML-aanipiiri, luku 8.3). Until the engine's loader
//! reads the sound blocks (step 6) the file is read by `rlml-audio`'s own
//! reader, which reads the sound blocks and passes over the rest.

use std::path::PathBuf;
use std::process::ExitCode;

pub fn main(args: &[String]) -> ExitCode {
    let mut file: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut seed = 1u64;
    let mut list = false;
    let mut play = false;
    let mut singing = false;
    let mut cues: Option<String> = None;
    let mut room: Option<String> = None;
    let mut seconds: Option<f32> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" if i + 1 < args.len() => {
                out = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--seed" if i + 1 < args.len() => match args[i + 1].parse() {
                Ok(n) => {
                    seed = n;
                    i += 1;
                }
                Err(_) => {
                    eprintln!("--seed takes a number");
                    return ExitCode::from(2);
                }
            },
            "--list" => list = true,
            "--play" => play = true,
            "--singing" => singing = true,
            "--cue" if i + 1 < args.len() => {
                cues = Some(args[i + 1].clone());
                i += 1;
            }
            "--room" if i + 1 < args.len() => {
                room = Some(args[i + 1].clone());
                i += 1;
            }
            "--seconds" if i + 1 < args.len() => match args[i + 1].parse::<f32>() {
                Ok(n) if n > 0.0 && n <= 600.0 => {
                    seconds = Some(n);
                    i += 1;
                }
                _ => {
                    eprintln!("--seconds takes a number of seconds, 0..600");
                    return ExitCode::from(2);
                }
            },
            a if file.is_none() && !a.starts_with('-') => file = Some(PathBuf::from(a)),
            a if name.is_none() && !a.starts_with('-') => name = Some(a.to_string()),
            a => {
                eprintln!("rlml audio: unknown argument `{a}`\n\n{}", super::USAGE);
                return ExitCode::from(2);
            }
        }
        i += 1;
    }
    let Some(file) = file else {
        eprintln!("{}", super::USAGE);
        return ExitCode::from(2);
    };
    // `audio` paths are relative to the file
    let r = match rlml_audio::parse::read_file(&file) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    for w in &r.warnings {
        eprintln!("{}:{}: warning: {}", file.display(), w.line, w.text);
    }
    for e in &r.errors {
        eprintln!("{}:{}: error: {}", file.display(), e.line, e.text);
    }
    if !r.errors.is_empty() {
        return ExitCode::FAILURE;
    }
    if list || name.is_none() {
        for s in &r.bank.sfx {
            println!("{}", s.name);
        }
        for s in &r.bank.songs {
            println!("{} (midi)", s.name);
        }
        return ExitCode::SUCCESS;
    }
    let name = name.unwrap();
    // a song plays once as the music, `--seconds` cutting it short
    let sfx = r.bank.find(&name);
    let song = if sfx.is_none() {
        r.bank.find_song(&name)
    } else {
        None
    };
    let Some(index) = sfx.or(song) else {
        eprintln!("rlml audio: no sound `{name}` in {}", file.display());
        return ExitCode::FAILURE;
    };
    if singing {
        // only the singing, as the file that `sing from` reads in its place
        let ready = song
            .and_then(|i| r.bank.songs[i].singing.as_ref())
            .and_then(|s| s.samples());
        let Some((channels, samples)) = ready else {
            eprintln!("rlml audio: `{name}` has no singing to render");
            return ExitCode::FAILURE;
        };
        let out = out.unwrap_or_else(|| PathBuf::from(format!("{name}.ogg")));
        return save(&out, &samples, channels);
    }
    let room = match room {
        None => None,
        Some(name) => match r.bank.find_room(&name) {
            Some(i) => Some(i),
            None => {
                eprintln!("rlml audio: no room `{name}` in {}", file.display());
                return ExitCode::FAILURE;
            }
        },
    };
    let looped = song.is_none() && r.bank.sfx[index].looped;
    let fade = (1.2 * rlml_audio::RATE as f32) as u32;
    let bank = r.bank;
    let mut engine = rlml_audio::Engine::new(bank.clone(), seed);
    engine.set_room(room, 0);
    if let Some(cues) = cues {
        let Some(first) = song else {
            eprintln!("rlml audio: --cue changes a song's parts, and `{name}` is not a song");
            return ExitCode::from(2);
        };
        let samples = match play_cues(&mut engine, &bank, first, &cues, seconds) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("rlml audio: --cue: {e}");
                return ExitCode::from(2);
            }
        };
        let out = out.unwrap_or_else(|| PathBuf::from(format!("{name}.wav")));
        return save(&out, &samples, 2);
    }
    // a song by itself has all its layers
    engine.set_tension(100.0);
    let samples = if song.is_some() {
        engine.render_song(index, seconds.unwrap_or(600.0))
    } else if looped {
        // a loop plays as the ambience, faded in as a map's would be
        engine.set_ambience(Some(index), fade);
        engine.render_for(seconds.unwrap_or(10.0))
    } else {
        engine.render_one(index, seconds.unwrap_or(60.0))
    };
    let length = samples.len() as f32 / 2.0 / rlml_audio::RATE as f32;
    if play {
        // the same sound through the device, for as long as it rendered
        let mut dev = match rlml_audio::out::Device::open(rlml_audio::Engine::new(bank, seed)) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("rlml audio: {e}");
                return ExitCode::FAILURE;
            }
        };
        dev.set_room(room, 0);
        if song.is_some() {
            dev.set_tension(100.0);
            dev.change_music(rlml_audio::engine::Change {
                song: Some(index),
                ..Default::default()
            });
        } else if looped {
            dev.set_ambience(Some(index), fade);
        } else {
            dev.play(index, Default::default(), 0);
        }
        println!("{name} on {}: {length:.3} s", dev.name);
        std::thread::sleep(std::time::Duration::from_secs_f32(length + 0.2));
        if looped {
            dev.set_ambience(None, rlml_audio::RATE / 20);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if dev.frames() == 0 {
            eprintln!("rlml audio: {} played nothing", dev.name);
            return ExitCode::FAILURE;
        }
        if out.is_none() {
            return ExitCode::SUCCESS;
        }
    }
    let out = out.unwrap_or_else(|| PathBuf::from(format!("{name}.wav")));
    save(&out, &samples, 2)
}

/// What a cue does.
enum Cue {
    Music(rlml_audio::engine::Change),
    Tension(f32),
    Stinger(usize, Option<rlml_audio::suite::At>),
}

/// `TIME NAME [now|beat|bar|end], …`: the music from song `first`, changed
/// at the times as a game would, and a line for every file that starts.
/// `TIME stinger SONG [now|beat|bar|end]` plays a song over the music, and
/// `TIME tension N` sets the game's tension, 0 until then, and a line tells
/// when the music's layers follow it.
/// `NAME` is a part of its suite or any song. A part that plays once is
/// asked for as by the logic, others as by the game's state.
fn play_cues(
    e: &mut rlml_audio::Engine,
    bank: &rlml_audio::bank::Bank,
    first: usize,
    cues: &str,
    seconds: Option<f32>,
) -> Result<Vec<f32>, String> {
    use rlml_audio::engine::Change;
    use rlml_audio::suite::At;
    let rate = rlml_audio::RATE as f32;
    let suite = bank.songs[first].part.map(|(s, _)| &bank.suites[s]);
    let mut list: Vec<(u64, Cue)> = vec![];
    for cue in cues.split(',') {
        let w: Vec<&str> = cue.split_whitespace().collect();
        let seconds = |time: &str| -> Result<u64, String> {
            let sec: f32 = time
                .strip_suffix('s')
                .and_then(|t| t.parse().ok())
                .filter(|t| (0.0..=600.0).contains(t))
                .ok_or(format!("`{time}` is not a time such as `9.5s`"))?;
            Ok((sec * rate) as u64)
        };
        if let [t, "tension", n] = w[..] {
            let n: f32 = n
                .parse()
                .ok()
                .filter(|n| (0.0..=100.0).contains(n))
                .ok_or(format!("`tension {n}`: it is 0 to 100"))?;
            list.push((seconds(t)?, Cue::Tension(n)));
            continue;
        }
        let place = |a: &str| At::from_word(a).ok_or(format!("`{a}` is not now, beat, bar or end"));
        if let [t, "stinger", name, ref at @ ..] = w[..]
            && at.len() < 2
        {
            let song = bank.find_song(name).ok_or(format!("no song `{name}`"))?;
            let at = at.first().map(|a| place(a)).transpose()?;
            list.push((seconds(t)?, Cue::Stinger(song, at)));
            continue;
        }
        let (time, name, at) = match w[..] {
            [t, n] => (t, n, None),
            [t, n, a] => (t, n, Some(place(a)?)),
            _ => return Err(format!("`{}` is not `TIME NAME`", cue.trim())),
        };
        let time = seconds(time)?;
        let own = suite.and_then(|s| bank.find_song(&format!("{}.{name}", s.name)));
        let song = own
            .or_else(|| bank.find_song(name))
            .ok_or(format!("no part or song `{name}`"))?;
        let once = bank.songs[song]
            .part
            .is_some_and(|(s, p)| bank.suites[s].parts[p].once());
        let change = Change {
            song: Some(song),
            fade: 2 * rlml_audio::RATE,
            at,
            state: !once && at.is_none(),
            ..Change::default()
        };
        list.push((time, Cue::Music(change)));
    }
    list.sort_by_key(|c| c.0);
    let last = list.last().map_or(0.0, |c| c.0 as f32 / rate);
    let end = (seconds.unwrap_or(last + 15.0) * rate) as u64;
    // the tension at the start is there before the music
    if let Some((0, Cue::Tension(n))) = list.iter().find(|c| matches!(c, (0, Cue::Tension(_)))) {
        e.set_tension(*n);
    }
    if !list.iter().any(|c| matches!(c, (0, Cue::Music(_)))) {
        e.set_music(Some(first), 0, 0);
    }
    let short = |i: usize| {
        let name = &bank.songs[i].name;
        let own = suite.and_then(|s| name.strip_prefix(&format!("{}.", s.name)));
        own.unwrap_or(name).to_string()
    };
    let mut out = vec![];
    let mut was: Option<(usize, usize, u64)> = None;
    let mut list = list.into_iter().peekable();
    let mut block = [0.0f32; 2 * 32];
    let mut felt = e.felt_tension();
    let mut fill = None;
    while e.clock() < end {
        while let Some((t, c)) = list.next_if(|c| c.0 <= e.clock()) {
            let time = t as f32 / rate;
            match c {
                Cue::Music(c) => {
                    if let Some(i) = c.song.filter(|_| t > 0) {
                        println!("{time:7.2} s  asked for {}", short(i));
                    }
                    e.change_music(c);
                }
                Cue::Stinger(i, at) => {
                    println!("{time:7.2} s  asked for the stinger {}", short(i));
                    e.stinger(i, at);
                }
                Cue::Tension(n) => {
                    println!("{time:7.2} s  tension {n}");
                    e.set_tension(n);
                }
            }
        }
        e.render(&mut block);
        out.extend_from_slice(&block);
        if felt != e.felt_tension() {
            felt = e.felt_tension();
            println!("{:7.2} s  the layers up to {felt}", e.clock() as f32 / rate);
        }
        if fill != e.playing_fill() {
            fill = e.playing_fill();
            if let Some(i) = fill {
                println!("{:7.2} s  {} fills", e.clock() as f32 / rate, short(i));
            }
        }
        let now = e.playing_file();
        if now != was {
            if let Some((song, file, clock)) = now {
                let (s, p) = bank.songs[song].part.unwrap_or_default();
                let part = &bank.suites[s].parts[p];
                // the old file's bars that have begun, less the one that would
                let after = was.map_or(String::new(), |(old, k, from)| {
                    let (s, p) = bank.songs[old].part.unwrap_or_default();
                    let f = &bank.suites[s].parts[p].files[k];
                    let ms = (clock - from) as f64 * 1000.0 / rate as f64;
                    let n = f.beats.iter().filter(|b| b.bar && b.ms < ms - 1.0).count();
                    format!(", after bar {n} of {}", short(old))
                });
                println!(
                    "{:7.2} s  {} ({}, {:.0} bpm){after}",
                    clock as f32 / rate,
                    short(song),
                    part.files[file].name,
                    part.files[file].tempo,
                );
            }
            was = now;
        }
    }
    Ok(out)
}

/// Writes interleaved samples as OGG Vorbis or WAV, by the file's name.
fn save(out: &std::path::Path, samples: &[f32], channels: usize) -> ExitCode {
    let ogg_name = out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ogg"));
    let made = if ogg_name {
        ogg(samples, channels)
    } else {
        let mut bytes = vec![];
        rlml_audio::wav::write(&mut bytes, samples, channels as u16)
            .map(|_| bytes)
            .map_err(|e| e.to_string())
    };
    if let Err(e) = made.and_then(|b| std::fs::write(out, b).map_err(|e| e.to_string())) {
        eprintln!("{}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    let length = samples.len() as f32 / channels as f32 / rlml_audio::RATE as f32;
    let peak = samples.iter().fold(0.0f32, |p, x| p.max(x.abs()));
    println!("{}: {length:.3} s, peak {peak:.2}", out.display());
    ExitCode::SUCCESS
}

/// OGG Vorbis at quality 5, about 160 kb/s in stereo. The same samples give
/// the same file.
fn ogg(samples: &[f32], channels: usize) -> Result<Vec<u8>, String> {
    use std::num::{NonZeroU8, NonZeroU32};
    use vorbis_rs::{VorbisBitrateManagementStrategy, VorbisEncoderBuilder};
    let fail = |e: vorbis_rs::VorbisError| e.to_string();
    let rate = NonZeroU32::new(rlml_audio::RATE).ok_or("no rate")?;
    let count = NonZeroU8::new(channels as u8).ok_or("no channels")?;
    let mut enc = VorbisEncoderBuilder::new_with_serial(rate, count, vec![], 1)
        .bitrate_management_strategy(VorbisBitrateManagementStrategy::QualityVbr {
            target_quality: 0.5,
        })
        .build()
        .map_err(fail)?;
    for block in samples.chunks(4096 * channels) {
        let apart: Vec<Vec<f32>> = (0..channels)
            .map(|c| block.iter().skip(c).step_by(channels).copied().collect())
            .collect();
        enc.encode_audio_block(&apart).map_err(fail)?;
    }
    enc.finish().map_err(fail)
}

#[cfg(test)]
mod tests {
    /// The written OGG reads back in time and at its level.
    #[test]
    fn ogg_comes_back() {
        let n = rlml_audio::RATE as usize;
        let x: Vec<f32> = (0..n)
            .flat_map(|i| {
                let t = i as f32 / n as f32;
                [(t * 2764.0).sin() * 0.5, (t * 4146.0).sin() * 0.25]
            })
            .collect();
        let file = super::ogg(&x, 2).unwrap();
        assert_eq!(file, super::ogg(&x, 2).unwrap());
        let p = rlml_audio::sample::load_bytes(file).unwrap();
        assert_eq!((p.rate, p.channels), (rlml_audio::RATE, 2));
        assert!(p.frames().abs_diff(n) < 2048, "{}", p.frames());
        for i in (2000..n - 2000).step_by(97) {
            for c in 0..2 {
                let d = p.get(i, c) - x[i * 2 + c];
                assert!(d.abs() < 0.03, "{i} {c}: {d}");
            }
        }
    }
}
