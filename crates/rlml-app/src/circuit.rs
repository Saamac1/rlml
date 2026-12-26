//! The app's cues played on the sound circuit (M 7.6), by name: the
//! terminal plays them on the audio device, the browser on a circuit its
//! worker renders.

use crate::sound::{Cue, SoundOut};
use rlml_audio::bank::{Bank, Speech as SpeechSetting, VoiceDef};
use rlml_audio::circuit::Circuit;
use rlml_audio::engine::Change;
use rlml_audio::parse::{GameFile, Note, Read};
use rlml_audio::sample::Pcm;
use rlml_audio::speech;
use rlml_audio::suite::At;
use rlml_audio::voice::Play;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

pub use rlml_audio::parse::{read_game, read_game_from};

/// Reads the bank from a model's files, or tells of the first error.
pub type BankReader = Box<dyn FnMut(&rlml_core::model::Model) -> Result<Bank, String>>;

/// The circuit's bank and the circuit that plays it: a device, or one the
/// front end renders itself.
pub struct CircuitSound<C: Circuit> {
    bank: Bank,
    circuit: C,
    reader: Option<BankReader>,
    /// The continuous sounds playing, by the app's handle.
    sources: Vec<(u64, rlml_audio::engine::Handle)>,
    /// The game's `play` handles and the device's, newest last; the oldest
    /// go when there are many, as their sounds have long ended.
    handles: std::collections::VecDeque<(u64, rlml_audio::engine::Handle)>,
    speech: Speech,
}

/// A narrated line that has waited this long is not spoken
/// (RLML-aanipiiri 7.1).
const NARRATE_WAIT: u64 = 2 * rlml_audio::RATE as u64;

/// Lines being rendered and waiting to speak, and the one speaking.
#[derive(Default)]
struct Speech {
    /// In the order they speak: a `say` line goes first.
    lines: std::collections::VecDeque<Line>,
    next: u64,
    /// The line speaking: its handle and when it ends, on the clock.
    speaking: Option<(rlml_audio::engine::Handle, u64, bool)>,
    /// The last lines' samples: the audio thread lets its copy go when the
    /// line ends, and this one is freed here.
    kept: std::collections::VecDeque<Arc<Pcm>>,
    /// Who renders the lines, if not this side's threads.
    elsewhere: Option<Rc<RefCell<Elsewhere>>>,
    #[cfg(not(target_arch = "wasm32"))]
    done: Option<(
        std::sync::mpsc::Sender<Rendered>,
        std::sync::mpsc::Receiver<Rendered>,
    )>,
}

/// A line for someone else to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub id: u32,
    /// The voice's name in the bank.
    pub voice: String,
    pub text: String,
}

/// The lines that the front end has rendered elsewhere, as the browser
/// does in a worker of its own: a line takes longer than the sound of a
/// slow device may wait. It lives over games, and so do its ids: a line of
/// the game before is nobody's.
#[derive(Default)]
pub struct Elsewhere {
    last: u32,
    /// Not taken yet.
    asked: std::collections::VecDeque<Ask>,
    /// Taken and not made yet.
    taken: Vec<Ask>,
    made: Vec<(u32, Option<Arc<Pcm>>)>,
}

impl Elsewhere {
    fn ask(&mut self, voice: &str, text: String) -> u32 {
        self.last = self.last.wrapping_add(1);
        self.asked.push_back(Ask {
            id: self.last,
            voice: voice.into(),
            text,
        });
        self.last
    }

    /// The next line to render.
    pub fn take(&mut self) -> Option<Ask> {
        let a = self.asked.pop_front()?;
        self.taken.push(a.clone());
        Some(a)
    }

    /// The line's samples ([`speech::render`]).
    pub fn made(&mut self, id: u32, samples: &[f32]) {
        self.taken.retain(|a| a.id != id);
        self.made.push((id, speech::pcm(samples)));
    }

    /// Whoever took the lines is gone: those not made are to be taken
    /// again.
    pub fn give_back(&mut self) {
        for a in std::mem::take(&mut self.taken).into_iter().rev() {
            self.asked.push_front(a);
        }
    }

    /// A new game: the old one's lines are not needed.
    pub fn clear(&mut self) {
        self.asked.clear();
        self.taken.clear();
        self.made.clear();
    }
}

/// A line's id and its samples, from the thread that rendered it.
#[cfg(not(target_arch = "wasm32"))]
type Rendered = (u64, Option<Arc<Pcm>>);

struct Line {
    id: u64,
    narrate: bool,
    /// When it was asked for, on the circuit's clock.
    asked: u64,
    bus: usize,
    gain: f32,
    /// What it says, until its rendering starts.
    text: Option<(String, VoiceDef)>,
    /// `None` while it renders; `Some(None)` had nothing to say.
    pcm: Option<Option<Arc<Pcm>>>,
}

impl<C: Circuit> CircuitSound<C> {
    /// Asks for a line. A `say` line renders at once and goes before the
    /// narration; the narration renders when its turn comes, as one
    /// utterance with the messages waiting with it (as Kapteeni Aaltola's
    /// narrator reads them).
    fn ask_line(&mut self, text: String, voice: VoiceDef, narrate: bool) {
        let s = &mut self.speech;
        s.next += 1;
        let mut line = Line {
            id: s.next,
            narrate,
            asked: self.circuit.clock(),
            bus: self.bank.voice_bus(&voice),
            gain: voice.gain,
            text: Some((text, voice)),
            pcm: None,
        };
        if narrate {
            s.lines.push_back(line);
        } else {
            s.render(&mut line);
            s.lines.retain(|l| l.narrate);
            s.lines.push_front(line);
        }
    }

    /// Starts the first line when it has rendered and nothing speaks
    /// before it: a `say` line cuts the narration.
    fn speak_lines(&mut self) {
        let clock = self.circuit.clock();
        let s = &mut self.speech;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, rx)) = &s.done {
            while let Ok((id, pcm)) = rx.try_recv() {
                if let Some(l) = s.lines.iter_mut().find(|l| l.id == id) {
                    l.pcm = Some(pcm);
                }
            }
        }
        if let Some(e) = &s.elsewhere {
            for (id, pcm) in e.borrow_mut().made.drain(..) {
                if let Some(l) = s.lines.iter_mut().find(|l| l.id == id as u64) {
                    l.pcm = Some(pcm);
                }
            }
        }
        if s.speaking.is_some_and(|(_, end, _)| clock >= end) {
            s.speaking = None;
        }
        // narration that has waited too long is passed over
        s.lines.retain(|l| {
            !l.narrate || l.text.is_none() || clock.saturating_sub(l.asked) < NARRATE_WAIT
        });
        if s.speaking.is_none()
            && s.lines
                .front()
                .is_some_and(|l| l.narrate && l.text.is_some())
        {
            // the messages waiting speak as one
            let mut first = s.lines.pop_front().unwrap();
            while let Some(l) = s
                .lines
                .front_mut()
                .filter(|l| l.narrate && l.text.is_some())
            {
                let (more, _) = l.text.take().unwrap();
                s.lines.pop_front();
                if let Some((text, _)) = &mut first.text {
                    text.push(' ');
                    text.push_str(&more);
                }
            }
            s.render(&mut first);
            s.lines.push_front(first);
        }
        let Some(first) = s.lines.front() else { return };
        if first.pcm.is_none() || (first.narrate && s.speaking.is_some()) {
            return;
        }
        let first = s.lines.pop_front().unwrap();
        let Some(Some(pcm)) = first.pcm else { return };
        if let Some((h, _, _)) = s.speaking.take() {
            self.circuit.stop(h, speech::CUT_FADE);
        }
        let end = clock + pcm.frames() as u64;
        let h = self.circuit.speak(pcm.clone(), first.bus, first.gain);
        s.speaking = Some((h, end, first.narrate));
        if s.kept.len() >= 4 {
            s.kept.pop_front();
        }
        s.kept.push_back(pcm);
    }
}

impl Speech {
    /// Renders a line: elsewhere if someone does it, or on a thread of its
    /// own where there are threads.
    fn render(&mut self, line: &mut Line) {
        let Some((text, voice)) = line.text.take() else {
            return;
        };
        if let Some(e) = &self.elsewhere {
            line.id = e.borrow_mut().ask(&voice.name, text) as u64;
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, _) = self.done.get_or_insert_with(std::sync::mpsc::channel);
            let tx = tx.clone();
            let id = line.id;
            std::thread::spawn(move || {
                let _ = tx.send((id, speech::render_pcm(&text, &voice)));
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            line.pcm = Some(speech::render_pcm(&text, &voice));
        }
    }
}

/// `play` handles kept for `stop`.
const HANDLES: usize = 512;

impl<C: Circuit> CircuitSound<C> {
    /// Plays `bank` on `circuit`, which plays the same bank.
    pub fn new(bank: Bank, circuit: C) -> CircuitSound<C> {
        CircuitSound {
            bank,
            circuit,
            reader: None,
            sources: vec![],
            handles: std::collections::VecDeque::new(),
            speech: Speech::default(),
        }
    }

    /// How `f5` reads the sounds again (M 5.7).
    pub fn with_reader(mut self, reader: BankReader) -> CircuitSound<C> {
        self.reader = Some(reader);
        self
    }

    /// The lines are rendered by whoever takes them from `e`.
    pub fn with_elsewhere(mut self, e: Rc<RefCell<Elsewhere>>) -> CircuitSound<C> {
        e.borrow_mut().clear();
        self.speech.elsewhere = Some(e);
        self
    }

    fn music(&mut self, name: Option<String>, fade: f32, from: f32, at: Option<At>, state: bool) {
        let song = name.as_ref().and_then(|n| self.bank.find_song(n));
        let sound = name.as_ref().and_then(|n| self.bank.find(n));
        self.prepare_singing(song);
        match (song, sound) {
            (None, Some(s)) => self.circuit.set_music_sound(Some(s), samples(fade)),
            _ => self.circuit.change_music(Change {
                song,
                fade: samples(fade),
                from_ms: (from.max(0.0) * 1000.0) as u32,
                at,
                state,
            }),
        }
    }

    /// A song's singing is rendered from its first play on.
    fn prepare_singing(&self, song: Option<usize>) {
        if let Some(s) = song.and_then(|i| self.bank.songs[i].singing.as_ref()) {
            s.prepare();
        }
    }

    pub fn circuit(&self) -> &C {
        &self.circuit
    }
}

/// Fades in samples at 44.1 kHz.
fn samples(seconds: f32) -> u32 {
    (seconds.max(0.0) * rlml_audio::RATE as f32) as u32
}

impl<C: Circuit> SoundOut for CircuitSound<C> {
    fn reload(&mut self, m: &rlml_core::model::Model) -> Result<(), String> {
        let Some(read) = self.reader.as_mut() else {
            return Ok(());
        };
        let bank = read(m)?;
        self.circuit.swap_bank(bank.clone());
        // the player's speech mode stays
        let speech = self.bank.speech;
        self.bank = bank;
        self.bank.speech = speech;
        // the old handles name the old bank's sounds, which play out
        Ok(())
    }

    fn cue(&mut self, cue: Cue) {
        match cue {
            Cue::Play {
                sound,
                gain,
                pan,
                pitch,
                handle,
                far,
            } => {
                // a name the circuit does not know stays silent; `check`
                // has told of it
                if let Some(i) = self.bank.find(&sound) {
                    let args = Play {
                        gain,
                        pan,
                        pitch,
                        far,
                        ..Play::default()
                    };
                    let h = self.circuit.play(i, args, 0);
                    if let Some(game) = handle {
                        // a continuous sound's handle stays until it stops
                        if game & crate::sound::SOURCE_HANDLE != 0 {
                            self.sources.push((game, h));
                            return;
                        }
                        if self.handles.len() >= HANDLES {
                            self.handles.pop_front();
                        }
                        self.handles.push_back((game, h));
                    }
                }
            }
            Cue::Steer {
                handle,
                gain,
                pan,
                far,
            } => {
                if let Some((_, h)) = self.sources.iter().find(|(g, _)| *g == handle) {
                    self.circuit.steer(*h, gain, pan, far);
                }
            }
            Cue::Stop { handle, fade } if handle & crate::sound::SOURCE_HANDLE != 0 => {
                if let Some(k) = self.sources.iter().position(|(g, _)| *g == handle) {
                    let (_, h) = self.sources.swap_remove(k);
                    self.circuit.stop(h, samples(fade));
                }
            }
            Cue::Stop { handle, fade } => {
                if let Some(k) = self.handles.iter().position(|(g, _)| *g == handle) {
                    let (_, h) = self.handles.remove(k).unwrap();
                    self.circuit.stop(h, samples(fade));
                }
            }
            Cue::Room(name, fade) => {
                let room = name.and_then(|n| self.bank.find_room(&n));
                self.circuit.set_room(room, samples(fade));
            }
            Cue::Ambience(name, fade) => {
                let sfx = name.and_then(|n| self.bank.find(&n));
                self.circuit.set_ambience(sfx, samples(fade));
            }
            // a song, or a sound (`audio … loop`) as the music
            Cue::Music(name, fade, from) => self.music(name, fade, from, None, true),
            Cue::MusicCall {
                name,
                fade,
                from,
                at,
            } => {
                let at = at.and_then(|w| At::from_word(&w));
                self.music(name, fade, from, at, false);
            }
            Cue::Tension(t) => self.circuit.set_tension(t as f32),
            Cue::Stinger(name, at) => {
                if let Some(i) = self.bank.find_song(&name) {
                    self.prepare_singing(Some(i));
                    self.circuit.stinger(i, at.and_then(|w| At::from_word(&w)));
                }
            }
            Cue::BusVolume { bus, to, fade } => self.circuit.set_bus_volume(bus, to, fade),
            Cue::Say {
                text,
                voice,
                narrate,
            } => {
                let on = match self.bank.speech {
                    SpeechSetting::Off => false,
                    SpeechSetting::Say => !narrate,
                    SpeechSetting::All => true,
                };
                let name = if narrate {
                    Some(self.bank.narrator.clone())
                } else {
                    voice
                };
                // a speaker without a voice says nothing
                if let Some(v) = name.and_then(|n| self.bank.find_voice(&n))
                    && on
                {
                    let v = self.bank.voices[v].clone();
                    self.ask_line(text, v, narrate);
                    self.speak_lines();
                }
            }
            Cue::Speech(mode) => {
                self.bank.speech = match mode {
                    crate::sound::SpeechMode::Speakers => SpeechSetting::Say,
                    crate::sound::SpeechMode::All => SpeechSetting::All,
                    crate::sound::SpeechMode::Off => SpeechSetting::Off,
                };
                // what is no longer spoken stops
                let s = &mut self.speech;
                let keep = |narrate: bool| match mode {
                    crate::sound::SpeechMode::Off => false,
                    crate::sound::SpeechMode::Speakers => !narrate,
                    crate::sound::SpeechMode::All => true,
                };
                s.lines.retain(|l| keep(l.narrate));
                if let Some((h, _, narrate)) = s.speaking
                    && !keep(narrate)
                {
                    self.circuit.stop(h, speech::CUT_FADE);
                    s.speaking = None;
                }
            }
            Cue::Hush => {
                self.speech.lines.retain(|l| l.narrate);
                if let Some((h, _, false)) = self.speech.speaking {
                    self.circuit.stop(h, speech::CUT_FADE);
                    self.speech.speaking = None;
                }
            }
        }
    }

    fn tick(&mut self) {
        self.speak_lines();
    }
}

/// A read's errors and warnings as `FILE:LINE: …` lines.
pub fn notes(read: &Read) -> (Vec<String>, Vec<String>) {
    let line = |kind: &str, n: &Note| match (n.file.as_str(), n.line) {
        ("", _) => format!("{kind}: {}", n.text),
        (f, 0) => format!("{f}: {kind}: {}", n.text),
        (f, l) => format!("{f}:{l}: {kind}: {}", n.text),
    };
    (
        read.errors.iter().map(|n| line("error", n)).collect(),
        read.warnings.iter().map(|n| line("warning", n)).collect(),
    )
}

/// A file of the game for the circuit's reader.
pub fn game_file(name: String, src: String, dir: std::path::PathBuf) -> GameFile {
    let markdown = name.ends_with(".md");
    GameFile {
        name,
        src,
        dir,
        markdown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rlml_audio::circuit::Local;

    fn bank() -> Bank {
        let src = "bus 3 role speech\n\nvoice V.A base mies\nvoice V.N base kertoja\n\n\
                   settings\n- speech all\n- narrator V.N\n";
        let r = rlml_audio::parse::read(src, false);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        r.bank
    }

    fn say(text: &str, narrate: bool) -> Cue {
        Cue::Say {
            text: text.into(),
            voice: (!narrate).then(|| "V.A".into()),
            narrate,
        }
    }

    /// Renders `n` frames and gives their peak, ticking as a game does.
    fn run(s: &mut CircuitSound<Rc<RefCell<Local>>>, l: &Rc<RefCell<Local>>, n: usize) -> f32 {
        let mut peak = 0.0f32;
        let mut buf = vec![0.0f32; 2048];
        for _ in 0..n / 1024 {
            s.tick();
            l.borrow_mut().render(&mut buf);
            peak = buf.iter().fold(peak, |m, x| m.max(x.abs()));
        }
        peak
    }

    /// Waits for the lines that render on their threads.
    fn rendered(s: &mut CircuitSound<Rc<RefCell<Local>>>) {
        for _ in 0..500 {
            s.tick();
            if s.speech
                .lines
                .iter()
                .all(|l| l.pcm.is_some() || l.text.is_some())
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the lines did not render");
    }

    #[test]
    fn lines_speak_in_turn_and_a_confirm_cuts() {
        let b = bank();
        let l = Rc::new(RefCell::new(Local::new(b.clone(), 1)));
        l.borrow_mut().render(&mut [0.0; 64]);
        let mut s = CircuitSound::new(b, l.clone());
        assert_eq!(run(&mut s, &l, 4096), 0.0);
        s.cue(say("Hei vaan.", false));
        rendered(&mut s);
        assert!(run(&mut s, &l, 8192) > 0.05, "the line speaks");
        // narration waits for the line
        s.cue(say("Kertoja puhuu.", true));
        s.cue(say("Ja jatkaa.", true));
        rendered(&mut s);
        run(&mut s, &l, 2048);
        assert_eq!(s.speech.lines.len(), 2, "they wait");
        assert!(matches!(s.speech.speaking, Some((_, _, false))));
        // the confirm cuts the line, and the narration speaks
        s.cue(Cue::Hush);
        rendered(&mut s);
        run(&mut s, &l, 8192);
        assert!(matches!(s.speech.speaking, Some((_, _, true))));
        assert!(s.speech.lines.is_empty(), "the two speak as one");
        // a `say` line cuts the narration
        s.cue(say("Hiljaa!", false));
        rendered(&mut s);
        run(&mut s, &l, 2048);
        assert!(matches!(s.speech.speaking, Some((_, _, false))));
        // and confirmed, all is quiet after the fade
        s.cue(Cue::Hush);
        run(&mut s, &l, 8192);
        assert_eq!(run(&mut s, &l, 4096), 0.0);
    }

    #[test]
    fn a_line_can_be_rendered_elsewhere() {
        let b = bank();
        let l = Rc::new(RefCell::new(Local::new(b.clone(), 1)));
        l.borrow_mut().render(&mut [0.0; 64]);
        let e = Rc::new(RefCell::new(Elsewhere::default()));
        let mut s = CircuitSound::new(b.clone(), l.clone()).with_elsewhere(e.clone());
        let samples = |a: &Ask| {
            let v = b.find_voice(&a.voice).unwrap();
            speech::render(&a.text, &b.voices[v])
        };
        s.cue(say("Hei vaan.", false));
        let a = e.borrow_mut().take().unwrap();
        assert_eq!((a.voice.as_str(), a.text.as_str()), ("V.A", "Hei vaan."));
        assert!(e.borrow_mut().take().is_none());
        assert_eq!(run(&mut s, &l, 4096), 0.0, "it waits");
        // whoever took it is gone: another takes it again
        e.borrow_mut().give_back();
        assert_eq!(e.borrow_mut().take(), Some(a.clone()));
        let x = samples(&a);
        e.borrow_mut().made(a.id, &x);
        assert!(run(&mut s, &l, 8192) > 0.05, "the line speaks");
        // a line confirmed before it was made is not spoken
        s.cue(Cue::Hush);
        run(&mut s, &l, 8192);
        s.cue(say("Myöhässä.", false));
        let late = e.borrow_mut().take().unwrap();
        s.cue(Cue::Hush);
        let x = samples(&late);
        e.borrow_mut().made(late.id, &x);
        assert_eq!(run(&mut s, &l, 8192), 0.0);
        // nor is one of the game before
        s.cue(say("Vanha.", false));
        let old = e.borrow_mut().take().unwrap();
        let mut s = CircuitSound::new(b.clone(), l.clone()).with_elsewhere(e.clone());
        s.cue(say("Uusi.", false));
        assert_ne!(e.borrow_mut().take().unwrap().id, old.id);
        e.borrow_mut().made(old.id, &x);
        assert_eq!(run(&mut s, &l, 8192), 0.0);
        // markup alone says nothing, and the next line comes
        s.cue(say("{}", false));
        let none = e.borrow_mut().take().unwrap();
        e.borrow_mut().made(none.id, &[]);
        run(&mut s, &l, 2048);
        assert!(s.speech.lines.is_empty());
    }

    #[test]
    fn speech_off_and_a_speaker_without_a_voice_say_nothing() {
        let mut b = bank();
        let l = Rc::new(RefCell::new(Local::new(b.clone(), 1)));
        let mut s = CircuitSound::new(b.clone(), l.clone());
        s.cue(Cue::Say {
            text: "Hei.".into(),
            voice: None,
            narrate: false,
        });
        assert!(s.speech.lines.is_empty());
        b.speech = rlml_audio::bank::Speech::Say;
        let mut s = CircuitSound::new(b, l);
        s.cue(say("Kertoja.", true));
        assert!(s.speech.lines.is_empty(), "narration is `speech all`");
    }
}
