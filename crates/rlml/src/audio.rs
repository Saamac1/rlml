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
    save(&out, &samples, 2)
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
