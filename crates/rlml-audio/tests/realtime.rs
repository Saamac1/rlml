//! The audio thread's rule: playing and rendering never allocate
//! (RLML-aanipiiri, luku 9).

use rlml_audio::voice::Play;
use rlml_audio::{Engine, parse};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct Counting;
static COUNT: AtomicUsize = AtomicUsize::new(0);
static WATCH: AtomicBool = AtomicBool::new(false);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if WATCH.load(Ordering::Relaxed) {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[test]
fn play_and_render_do_not_allocate() {
    let src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../lib/examples/aaltola/sfx.rlml"
    ))
    .unwrap();
    // the echo and ducking too
    let src = format!(
        "{src}\n\nbus BUS_SFX reverb 100% echo 30%\n\n\
         duck BUS_AMB under BUS_SFX to 50%\nduck BUS_SFX under SFX.TRAVEL to 40%\n\n\
         wave WAVE.SAW\n#\n##\n###\n####\n\n\
         audio \"tests/fixtures/tone.ogg\" as SFX.OGG\n\
         audio \"tests/fixtures/tone-float-stereo-48k.wav\" as AMB.ST loop from 100ms\n\
         audio \"tests/fixtures/tone.mp3\" as MUSIC.M stream loop\n\n\
         sfx SFX.WAVE\n- wave WAVE.SAW C3 glide C6 300ms env 1ms 300ms\n- sample SFX.OGG -5st low 2khz env 1ms 400ms\n\n\
         instrument INSTR.CHIME program 10 bank scifi\n- release 0.3\n\n\
         sfx SFX.NOTES\n- note INSTR.CHIME C5..E5 hold 50ms glide +5st 90ms low 3khz drive 20% with fm_index 1..4\n- note GM 49 E5 hold 80ms delay 20ms\n- note DRUMS 38\n\n\
         midi \"tests/fixtures/tune.mid\" as SONG.A loop bus 2\n- song reverb 0.3\n\n\
         midi \"tests/fixtures/tune.mid\" as SONG.B\n\n\
         duck BUS_SFX under SONG.B to 60%\n\n\
         voice VOICE.V base nainen\n\n\
         midi \"tests/fixtures/sung.mid\" as SONG.SUNG loop from 500ms\n- sing VOICE.V\n\n\
         suite SONG.S\n- part A \"tests/fixtures/sung.mid\" loop\n- part B \"tests/fixtures/tune.mid\" then A\n- part C \"tests/fixtures/sung.mid\"\n- A to C via B at beat\n- C to A fill C\n- layer \"Laulu\" from 40%\n- vary all expression 40%..100%\n- vary all reverb 90%..20%\n- vary \"Laulu\" detune 0c..12c\n- vary all low 400hz..12khz\n"
    );
    let mut r = parse::read(&src, false);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r.bank.echo.time = rlml_audio::bank::EchoTime::Note(3, 16);
    let n = r.bank.sfx.len();
    let rooms = [
        r.bank.find_room("ROOM.CAVE"),
        r.bank.find_room("ROOM.DECK"),
        None,
    ];
    let ambiences = [r.bank.find("AMB.CAVE"), r.bank.find("AMB.DECK"), None];
    let stream = r.bank.find("MUSIC.M").unwrap();
    // the stream's own thread decodes (and allocates); the count is of
    // the circuit only, so it starts once that is done
    while !r.bank.samples.iter().all(|s| s.pcm.done()) {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let ambiences = [ambiences[0], r.bank.find("AMB.ST"), ambiences[2]];
    let notes = r.bank.find("SFX.NOTES").unwrap();
    // the singing is rendered off the audio thread, as the stream is
    let sung = r.bank.find_song("SONG.SUNG").unwrap();
    r.bank.songs[sung].singing.as_ref().unwrap().finish();
    let part = |n: &str| r.bank.find_song(&format!("SONG.S.{n}"));
    let parts = [part("A"), part("C"), part("A"), part("B")];
    let mut e = Engine::new(r.bank, 7);
    let mut out = vec![0.0f32; 512 * 2];
    WATCH.store(true, Ordering::Relaxed);
    // more plays than voices: stealing, `max` and `gap` run too
    for k in 0..200 {
        e.play(k % n, Play::default(), (k * 37 % 300) as u32);
        // rooms and ambiences change while their tails and events ring
        if k % 50 == 0 {
            e.set_tempo(Some(90.0 + k as f32 / 2.0));
        }
        if k % 60 == 0 {
            // a loop and a stream, played and stopped
            let m = e.play(stream, Play::default(), 0);
            e.render(&mut out);
            if let Some(h) = m {
                e.stop(h, 441);
            }
        }
        if k % 30 == 0 {
            // the music changes, cross-fading, and a stinger plays over it
            e.set_music(
                [Some(0), Some(1), Some(sung), None][k / 30 % 4],
                4410,
                (k as u32 * 7) % 1500,
            );
            e.stinger(1, None);
            e.play(notes, Play::default(), 0);
        }
        if k % 40 == 0 {
            e.set_room(rooms[k / 40 % 3], 22_050);
            e.set_ambience(ambiences[k / 40 % 3], 22_050);
        }
        e.render(&mut out);
    }
    // a suite's files follow one another, and its parts change
    e.set_tempo(None);
    for k in 0..1600 {
        if k % 70 == 0 {
            e.set_tension((k * 13 % 101) as f32);
            e.stinger(1, Some(rlml_audio::suite::At::Beat));
        }
        if k % 100 == 0 {
            e.change_music(rlml_audio::engine::Change {
                song: parts[k / 100 % 4],
                state: k % 200 == 0,
                ..Default::default()
            });
        }
        e.render(&mut out);
    }
    WATCH.store(false, Ordering::Relaxed);
    assert_eq!(COUNT.load(Ordering::Relaxed), 0);
}
