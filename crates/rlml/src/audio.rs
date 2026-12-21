//! `rlml audio`: renders one sound, or a loop as the ambience, optionally
//! in a room, to a WAV file without an audio device, or with `--play`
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
            dev.set_music(Some(index), 0, 0);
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
    let mut bytes = vec![];
    if let Err(e) =
        rlml_audio::wav::write(&mut bytes, &samples, 2).and_then(|_| std::fs::write(&out, &bytes))
    {
        eprintln!("{}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    let peak = samples.iter().fold(0.0f32, |p, x| p.max(x.abs()));
    println!("{}: {length:.3} s, peak {peak:.2}", out.display());
    ExitCode::SUCCESS
}
