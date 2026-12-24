//! The game as the worker drives it: the terminal loop's steps without
//! its waiting, which the worker does with timers.
//!
//! 1. `next_frame` while it gives in-between frames, one each
//!    `frame_time` (M 7.2), then `draw`;
//! 2. events go in with `push` as they come, and wait for `step`;
//! 3. `step` when an event came or `wait` is over: the events, then a
//!    tick. Back to 1.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use rlml_app::app::App;
use rlml_app::events::{Event, Feed};
use rlml_core::model::Model;
use rlml_core::rt::world::RtResult;
use termplate_core::frame::Frame;
use termplate_core::style::StyleSheet;

pub struct Game {
    m: &'static Model,
    seed: u64,
    pub app: App<'static>,
    feed: Feed,
    events: Vec<Event>,
    frames: VecDeque<Frame>,
    /// The frame the page shows now.
    shown: Option<Frame>,
    sheet: StyleSheet,
    /// The data folder, once the worker has read it (`store.rs`).
    journal: Option<crate::store::Journal>,
    /// The in-between frames' sounds, each with its frame (M 7.6).
    frame_cues: VecDeque<Vec<rlml_app::sound::Cue>>,
    /// The game's sound: its bank and the circuit the worker renders.
    sound: Option<Sound>,
}

/// The game's songs and voices in a worker of their own, which renders
/// their singing and lines for the game's.
pub struct Singer {
    bank: rlml_audio::bank::Bank,
    /// Frames of each song given so far.
    given: Vec<usize>,
}

impl Singer {
    pub fn new(bank: rlml_audio::bank::Bank) -> Singer {
        Singer {
            given: vec![0; bank.songs.len()],
            bank,
        }
    }

    /// A line's samples in the voice of that name ([`Game::next_line`]).
    pub fn line(&self, voice: &str, text: &str) -> Vec<f32> {
        line(&self.bank, voice, text)
    }

    /// The song's next samples, a phrase's worth, and whether they are the
    /// last. A short phrase may give none yet.
    pub fn next(&mut self, song: usize) -> (Vec<f32>, bool) {
        let singing = self.bank.songs.get(song).and_then(|s| s.singing.as_ref());
        let Some(s) = singing else {
            return (vec![], true);
        };
        let more = s.advance();
        let new = s.rendered(self.given[song]);
        self.given[song] += new.len() / s.channels();
        (new, !more)
    }
}

fn line(bank: &rlml_audio::bank::Bank, voice: &str, text: &str) -> Vec<f32> {
    let voice = bank.find_voice(voice).map(|v| &bank.voices[v]);
    voice.map_or(vec![], |v| rlml_audio::speech::render(text, v))
}

/// The sound circuit the worker renders for the page's audio worklet.
struct Sound {
    bank: rlml_audio::bank::Bank,
    circuit: Rc<RefCell<rlml_audio::circuit::Local>>,
    lines: Rc<RefCell<rlml_app::circuit::Elsewhere>>,
}

impl Sound {
    fn attach(&self, app: &mut App<'static>) {
        let out = rlml_app::circuit::CircuitSound::new(self.bank.clone(), self.circuit.clone())
            .with_elsewhere(self.lines.clone());
        app.set_sound(Some(Box::new(out)));
    }
}

impl Game {
    /// A new game in a window of `size` cells. The model lives as long
    /// as the page.
    pub fn new(m: &'static Model, seed: u64, size: (usize, usize)) -> RtResult<Game> {
        let mut app = App::new(m, seed, size)?;
        app.view.truecolor = true;
        Ok(Game {
            m,
            seed,
            app,
            feed: Feed::default(),
            events: vec![],
            frames: VecDeque::new(),
            shown: None,
            sheet: StyleSheet::default(),
            journal: None,
            frame_cues: VecDeque::new(),
            sound: None,
        })
    }

    /// Gives the game its sound (D 12). The circuit is silent until the
    /// worker renders it, which it does once the page may sound.
    pub fn set_sound(&mut self, bank: rlml_audio::bank::Bank) {
        if bank.sfx.is_empty() && bank.songs.is_empty() && bank.voices.is_empty() {
            return;
        }
        let circuit = Rc::new(RefCell::new(rlml_audio::circuit::Local::new(
            bank.clone(),
            self.seed,
        )));
        let s = Sound {
            bank,
            circuit,
            lines: Rc::default(),
        };
        s.attach(&mut self.app);
        self.sound = Some(s);
    }

    /// Whether the game has sound to render.
    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }

    /// The next `frames` of sound as interleaved stereo at 44.1 kHz.
    pub fn render(&mut self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        if let Some(s) = &self.sound {
            s.circuit.borrow_mut().render(&mut out);
        }
        out
    }

    fn singing(&self, song: usize) -> Option<&std::sync::Arc<rlml_audio::singing::Singing>> {
        let songs = &self.sound.as_ref()?.bank.songs;
        songs.get(song)?.singing.as_ref()
    }

    /// The song whose singing was asked for and is not all here (D 12.9).
    /// A phrase takes longer to render than the sound may wait, so the
    /// worker has another worker do it ([`Singer`]).
    pub fn wants_singing(&self) -> Option<usize> {
        let songs = &self.sound.as_ref()?.bank.songs;
        (0..songs.len()).find(|&i| self.singing(i).is_some_and(|s| s.asked() && !s.ready()))
    }

    /// The next samples of a song's singing from [`Singer::next`].
    pub fn feed_singing(&self, song: usize, values: &[f32], done: bool) {
        if let Some(s) = self.singing(song) {
            s.feed(values, done);
        }
    }

    /// Renders one phrase here, when there is no other worker.
    pub fn sing_here(&self) {
        if let Some(s) = self.wants_singing().and_then(|i| self.singing(i)) {
            s.advance();
        }
    }

    /// Does someone in the game speak? Then the worker for the lines starts
    /// with it, so that the first line does not wait; otherwise it starts
    /// with the first line, such as the narrator's.
    pub fn speaks(&self) -> bool {
        use rlml_audio::bank::Speech;
        self.sound.as_ref().is_some_and(|s| match s.bank.speech {
            Speech::Off => false,
            Speech::All => true,
            Speech::Say => self.m.defs.values().any(|d| {
                d.kind == rlml_core::model::Kind::Entity
                    && d.block()
                        .is_some_and(|b| b.items.iter().any(|i| i.key() == "voice"))
            }),
        })
    }

    /// The next line to render, for [`Singer::line`].
    pub fn next_line(&self) -> Option<rlml_app::circuit::Ask> {
        self.sound.as_ref()?.lines.borrow_mut().take()
    }

    /// The line's samples. It speaks at the next tick.
    pub fn feed_line(&self, id: u32, samples: &[f32]) {
        if let Some(s) = &self.sound {
            s.lines.borrow_mut().made(id, samples);
        }
    }

    /// Renders the waiting lines here, when there is no other worker;
    /// `true` if there were any.
    pub fn speak_here(&self) -> bool {
        let Some(s) = &self.sound else { return false };
        s.lines.borrow_mut().give_back();
        let mut any = false;
        while let Some(a) = self.next_line() {
            self.feed_line(a.id, &line(&s.bank, &a.voice, &a.text));
            any = true;
        }
        any
    }

    /// The game's name, which names its data folder (D 3.2).
    pub fn name(&self) -> String {
        self.m
            .named_game()
            .map(|g| g.name.clone())
            .unwrap_or_default()
    }

    /// The data folder's files as the worker read them: saves in `saves/`
    /// and the profile. The game being played starts over with the
    /// profile (M 5.1).
    pub fn storage(&mut self, files: Vec<(String, String)>) -> RtResult<()> {
        let j = crate::store::Journal::new(files);
        self.attach(&j, true)?;
        self.journal = Some(j);
        self.shown = None;
        Ok(())
    }

    fn attach(&mut self, j: &crate::store::Journal, restart: bool) -> RtResult<()> {
        self.app.set_store(Box::new(j.store("saves/")));
        self.app.set_profile_store(Box::new(j.store("")), restart)
    }

    /// What the game wrote to its data folder since the last call, for the
    /// worker to write to OPFS: `(path, Some(text))` or `(path, None)` to
    /// remove.
    pub fn store_changes(&mut self) -> Vec<(String, Option<String>)> {
        self.journal
            .as_ref()
            .map(|j| j.take_changes())
            .unwrap_or_default()
    }

    /// A game over: the browser cannot close its tab, so a new game
    /// starts in the same window.
    pub fn restart(&mut self) -> RtResult<()> {
        let size = self.app.size;
        let (pixels, releases, key_releases) =
            (self.app.pixels, self.app.releases, self.app.key_releases);
        let shown = self.shown.take();
        let journal = self.journal.take();
        let sound = self.sound.take();
        *self = Game::new(self.m, self.seed, size)?;
        // the circuit plays on: the new game's sounds come on it
        if let Some(s) = sound {
            s.attach(&mut self.app);
            self.sound = Some(s);
        }
        self.app.pixels = pixels;
        self.app.releases = releases;
        self.app.key_releases = key_releases;
        self.shown = shown;
        if let Some(j) = journal {
            // the saves and the profile stay with the page
            self.attach(&j, true)?;
            self.journal = Some(j);
        }
        Ok(())
    }

    pub fn push(&mut self, ev: Event) {
        self.events.push(ev);
    }

    /// The events since the last step, then a tick, at `now`.
    pub fn step(&mut self, now: Duration) -> RtResult<()> {
        self.input(now)?;
        self.tick(now)
    }

    /// A step's first half: the events since the last step.
    pub fn input(&mut self, now: Duration) -> RtResult<()> {
        let events = std::mem::take(&mut self.events);
        if self.feed.apply(&mut self.app, events, now)? {
            self.shown = None;
        }
        Ok(())
    }

    /// A step's second half: the world's time goes on (M 6.1.2).
    pub fn tick(&mut self, now: Duration) -> RtResult<()> {
        self.app.tick(now)
    }

    /// Events wait for the next step.
    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    /// The next in-between frame's changed cells, if one is waiting.
    pub fn next_frame(&mut self) -> Option<Vec<u32>> {
        self.take_frames();
        let f = self.frames.pop_front()?;
        // a frame's sounds play as it shows (M 7.6)
        let cues = self.frame_cues.pop_front().unwrap_or_default();
        self.app.play_cues(cues);
        Some(self.show(f))
    }

    fn take_frames(&mut self) {
        let n = self.app.frames.len();
        self.frames.extend(self.app.frames.drain(..));
        let mut cues = std::mem::take(&mut self.app.frame_cues).into_iter();
        for _ in 0..n {
            self.frame_cues.push_back(cues.next().unwrap_or_default());
        }
    }

    /// The frame of now's changed cells.
    pub fn draw(&mut self) -> Vec<u32> {
        self.take_frames();
        self.frames.clear();
        // the frames not shown still sound
        for cues in std::mem::take(&mut self.frame_cues) {
            self.app.play_cues(cues);
        }
        let f = self.app.draw();
        self.show(f)
    }

    fn show(&mut self, f: Frame) -> Vec<u32> {
        let out = crate::cells::encode(&self.sheet, self.shown.as_ref(), &f);
        self.shown = Some(f);
        out
    }

    pub fn quit(&self) -> bool {
        self.app.quit
    }

    /// The scene's field that waits for typing: `text`, `number`, or empty
    /// without one (RS 9.7). The page brings up the phone's keyboard for
    /// it.
    pub fn field(&self) -> &'static str {
        use rlml_core::rt::world::{AskKind, Pause};
        match self.app.r.scene_pause() {
            Some(Pause::Ask {
                kind: AskKind::Text { .. },
                ..
            }) => "text",
            Some(Pause::Ask {
                kind: AskKind::Number { .. },
                ..
            }) => "number",
            _ => "",
        }
    }

    /// The time until a step matters without an event.
    pub fn wait(&self) -> Duration {
        self.app.wait()
    }

    pub fn frame_time(&self) -> Duration {
        self.app.frame_time()
    }

    pub fn bound_keys(&self) -> BTreeSet<String> {
        crate::keys::bound(&self.app.input.keys)
    }

    /// The log's lines as the player reads them, oldest first.
    pub fn log_lines(&self) -> Vec<String> {
        let w = &self.app.r.w;
        w.log
            .iter()
            .map(|l| w.text(&self.app.lang, &l.key, &l.args))
            .collect()
    }
}
