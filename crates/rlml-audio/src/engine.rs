//! The circuit: the voice pool, `max`/`gap`/`priority`, buses, the shared
//! reverb and its room, the ambience with its events, and the master with
//! its limiter (RLML-aanipiiri, luvut 3, 4 ja 6).
//!
//! The engine is driven by calls on one thread: offline (`rlml audio`, the
//! tests) directly, and in the app behind a command queue. Neither
//! [`Engine::play`] nor [`Engine::render`] allocates.

use crate::bank::{BUSES, Bank, DuckSource, MAX_DUCKS, MAX_EVENTS, Role};
use crate::dsp::{Echo, Fdn, Limiter, Rng};
use crate::layers::{Layers, PHRASE, Tension, Varying};
use crate::suite::{self, At, Next, Seq};
use crate::voice::{Play, STEAL_FADE, Voice};
use crate::{CONTROL, RATE};
use std::sync::Arc;

/// Effect voices (a setting of the circuit, not a limit of a style).
pub const VOICES: usize = 64;
/// Extra slots where stolen voices fade out while their successor plays.
const SPARE: usize = 8;
/// The send into the reverb is scaled so that a room's `reverb 80%` rings
/// as loud as synth.c's cave (`tests/aaltola.rs`).
const REVERB_SEND: f32 = 0.55;
/// Most event plays one block can start.
const EVENTS_PER_BLOCK: usize = 16;
/// Handles with this bit come from outside the circuit ([`Engine::play_as`]).
pub const OWN_HANDLES: u32 = 1 << 31;
/// The tempo the echo's `3/16` takes when no song plays (beats a minute).
pub const DEFAULT_TEMPO: f32 = 120.0;
/// A bus that ducks others: it ducks them fully from this level up
/// (dBFS, the block's peak), and not at all `DUCK_RANGE` dB under it.
const DUCK_FULL: f32 = -30.0;
const DUCK_RANGE: f32 = 20.0;

/// midisidious's output is scaled as its own tools scale it (`--level`).
pub(crate) const MUSIC_LEVEL: f32 = 0.1;
/// Voices of one song player.
const MUSIC_VOICES: usize = 32;

/// The players that take turns as the music. The third lets a short file's
/// last notes ring out while the two after it play.
const TURNS: usize = 4;
/// The player of stingers.
const STINGER: usize = TURNS;

/// A player of `midi` songs (D 12.1): some take turns as the music, so the
/// one fading out overlaps the next, and one plays stingers.
struct Player {
    mds: Box<midisidious::Mds>,
    /// The bank's song it plays, `None` when it is silent.
    song: Option<usize>,
    bus: usize,
    gain: f32,
    /// Fading out: it no longer counts as playing.
    stopping: bool,
    /// The fade-in: its gain now, and how much it rises a sample.
    level: f32,
    rise: f32,
    singing: crate::singing::Voice,
    /// A suite's file: it runs on over silence until the next one starts,
    /// and lets go of its notes this many samples from now.
    held: bool,
    let_go: Option<u64>,
    layers: Layers,
    varying: Varying,
}

impl Player {
    fn new(seed: u64) -> Player {
        Player {
            mds: Box::new(midisidious::Mds::with_voices(
                RATE as i32,
                seed as u32 | 1,
                MUSIC_VOICES,
            )),
            song: None,
            bus: 0,
            gain: 1.0,
            stopping: false,
            level: 1.0,
            rise: 0.0,
            singing: Default::default(),
            held: false,
            let_go: None,
            layers: Layers::default(),
            varying: Varying::default(),
        }
    }

    fn start(&mut self, bank: &Bank, i: usize, fade: u32, from_ms: u32, looped: bool) {
        let file = (&bank.songs[i].song, bank.songs[i].layers);
        self.start_file(bank, i, file, fade, from_ms, looped);
    }

    /// Starts a file in song `i`'s name: a suite's part has many. All its
    /// layers are heard until [`Player::layer`].
    fn start_file(
        &mut self,
        bank: &Bank,
        i: usize,
        (file, layers): (&Arc<midisidious::Song>, Layers),
        fade: u32,
        from_ms: u32,
        looped: bool,
    ) {
        let s = &bank.songs[i];
        self.mds.play_from(Some(file.clone()), from_ms);
        self.mds
            .set_loop(if looped { Some(s.loop_from) } else { None });
        self.singing.start(s.singing.clone(), self.mds.position());
        self.song = Some(i);
        self.bus = s.bus;
        self.gain = s.gain;
        self.stopping = false;
        self.level = if fade > 1 { 0.0 } else { 1.0 };
        self.rise = 1.0 / fade.max(1) as f32;
        self.held = s.part.is_some();
        self.let_go = None;
        self.layers = layers;
        // a song by itself is at its full tension
        self.varying = Varying::default();
        self.varying.follow(&self.layers, &mut self.mds, 100.0);
    }

    /// The layers are heard as the tension has them: up at once, down as
    /// their last notes end.
    fn layer(&mut self, t: &Tension) {
        for (ch, &from) in self.layers.from.iter().enumerate() {
            if from > 0 {
                self.mds.set_heard(ch as u8, t.hears(from));
            }
        }
    }

    /// The notes end and ring out.
    fn release(&mut self) {
        self.mds.release();
        self.held = false;
        self.let_go = None;
        self.stopping = true;
    }

    fn stop(&mut self, fade: u32) {
        if fade <= 1 {
            self.mds.play(None);
            self.singing.start(None, 0);
            self.song = None;
        } else {
            self.mds.stop(fade as f32 / RATE as f32);
        }
        self.stopping = true;
    }

    /// Plays the song on (counts as playing).
    fn on(&self) -> Option<usize> {
        self.song.filter(|_| !self.stopping)
    }

    /// Adds `n` samples to its bus.
    fn render(&mut self, bus: &mut [[f32; 2]]) {
        if self.song.is_none() {
            return;
        }
        // the song runs on while its singer still sings
        self.mds
            .hold(self.held || self.singing.sings(self.mds.position()));
        let g = self.gain * MUSIC_LEVEL;
        for s in bus {
            let (mut l, mut r) = (0.0, 0.0);
            let x = self.singing.sample(self.mds.position());
            self.mds.sample_with(&mut l, &mut r, x);
            if let Some(low) = &self.layers.low {
                [l, r] = self.varying.filter(low, [l, r]);
            }
            self.level = (self.level + self.rise).min(1.0);
            s[0] += l * g * self.level;
            s[1] += r * g * self.level;
        }
        self.varying.flush();
        if !self.mds.playing() {
            self.song = None;
        }
    }
}

/// A change of the music ([`Engine::change_music`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Change {
    /// The bank's song, or a suite's part; `None` is silence.
    pub song: Option<usize>,
    /// The cross-fade to another song, in samples.
    pub fade: u32,
    pub from_ms: u32,
    /// Where it happens; `None` is at once, or as the suite says.
    pub at: Option<At>,
    /// The game's state chose it (the map, an area or the `music` query),
    /// not the logic's `music(…)`.
    pub state: bool,
}

/// The reverb's settings, as they glide from one room to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wet {
    level: f32,
    rt60: f32,
    damp: f32,
}

const DRY: Wet = Wet {
    level: 0.0,
    rt60: 1.0,
    damp: 0.3,
};

pub struct Engine {
    bank: Box<Bank>,
    /// The bank before the last [`Engine::swap_bank`]: the sounds started
    /// before it play out with it (M 7.6).
    old: Option<Box<Bank>>,
    voices: Vec<Voice>,
    /// When each effect was last played, in samples (for `gap`).
    last: Vec<Option<u64>>,
    clock: u64,
    seed: u64,
    plays: u64,
    handles: u32,
    rng: Rng,
    buses: [[[f32; 2]; CONTROL]; BUSES],
    /// The layers' own reverb sends (`reverb P%`), bus by bus.
    sends: [[f32; CONTROL]; BUSES],
    limiter: Limiter,
    reverb: Fdn,
    wet: Wet,
    wet_from: Wet,
    wet_to: Wet,
    /// Samples left of the room's glide, and its length.
    glide_left: u32,
    glide_len: u32,
    room: Option<usize>,
    ambience: Option<Handle>,
    echo: Echo,
    tempo: f32,
    tempo_set: Option<f32>,
    /// How far each `duck` rule ducks now, 0..1.
    ducking: [f32; MAX_DUCKS],
    /// Each bus's ducked gain at the end of the last block.
    duck_gain: [f32; BUSES],
    /// The player's volumes (master, then each role) and what they were at
    /// the end of the last block: a change glides over one block.
    master: f32,
    player: [f32; 4],
    master_was: f32,
    player_was: [f32; 4],
    /// The logic's fader on each bus (`bus_volume`, M 9.3), where it glides
    /// to, and how much it moves a sample.
    fader: [f32; BUSES],
    fader_to: [f32; BUSES],
    fader_step: [f32; BUSES],
    /// The music's players (the one in `music` is the current one) and the
    /// stinger's.
    players: [Player; TURNS + 1],
    music: usize,
    /// The suite's place when the music is one's.
    seq: Option<Seq>,
    /// The music to go back to when a part has played once.
    home: Option<usize>,
    /// The part that plays now interrupts `home`.
    once: bool,
    /// A change to another song that waits this many samples.
    later: Option<(u64, Change)>,
    /// The clock at the last change of file.
    changed: u64,
    /// The game's tension, for the layers.
    tension: Tension,
    /// A stinger that waits: the samples left, and its song.
    sting: Option<(u64, usize)>,
    /// The player of the fill that plays up to the change that waits.
    fill: Option<usize>,
    /// The next beat in the music's file, and the sample it was looked for
    /// at: a loop goes back before it.
    beat: (u64, u64),
    /// Music that is an `audio` sound (or a looping `sfx`), as a voice.
    music_sound: Option<Handle>,
    /// The line speaking and the one fading out under it.
    speech: [crate::speech::Speaking; 2],
}

/// What [`Engine::swap_bank`] gives back, to be dropped off the audio
/// thread.
pub struct Swapped {
    pub bank: Option<Box<Bank>>,
    pub last: Vec<Option<u64>>,
}

/// A playing sound, for `stop`. It lives only for the session (M 9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle(pub u32);

impl Engine {
    pub fn new(bank: Bank, seed: u64) -> Engine {
        let last = vec![None; bank.sfx.len()];
        let mut e = Engine {
            bank: Box::new(bank),
            old: None,
            voices: vec![Voice::default(); VOICES + SPARE],
            last,
            clock: 0,
            seed,
            plays: 0,
            handles: 0,
            rng: Rng::new(seed),
            buses: [[[0.0; 2]; CONTROL]; BUSES],
            sends: [[0.0; CONTROL]; BUSES],
            limiter: Limiter::default(),
            reverb: Fdn::default(),
            wet: DRY,
            wet_from: DRY,
            wet_to: DRY,
            glide_left: 0,
            glide_len: 0,
            room: None,
            ambience: None,
            echo: Echo::default(),
            tempo: DEFAULT_TEMPO,
            tempo_set: None,
            ducking: [0.0; MAX_DUCKS],
            duck_gain: [1.0; BUSES],
            master: 0.0,
            player: [0.0; 4],
            master_was: 0.0,
            player_was: [0.0; 4],
            fader: [1.0; BUSES],
            fader_to: [1.0; BUSES],
            fader_step: [0.0; BUSES],
            players: [
                Player::new(seed ^ 0x6d75),
                Player::new(seed ^ 0x7369),
                Player::new(seed ^ 0x7374),
                Player::new(seed ^ 0x6669),
                Player::new(seed ^ 0x7375),
            ],
            music: 0,
            seq: None,
            home: None,
            once: false,
            later: None,
            changed: 0,
            tension: Tension::default(),
            sting: None,
            fill: None,
            beat: (0, 0),
            music_sound: None,
            speech: Default::default(),
        };
        for (k, v) in e.voices.iter_mut().enumerate() {
            v.notes = crate::voice::Notes::new(seed ^ k as u64);
        }
        e.master = e.bank.volume;
        e.player = e.bank.player;
        e.master_was = e.master;
        e.player_was = e.player;
        // a layer's own send rings in a dry room too
        e.reverb.set(DRY.rt60, DRY.damp, 0.0);
        e.set_echo();
        e.echo.settle();
        e
    }

    /// Sets the tempo (beats a minute) of an echo written as a note;
    /// `None` follows the song that plays, and without one it is
    /// [`DEFAULT_TEMPO`]. The repeats glide.
    pub fn set_tempo(&mut self, bpm: Option<f32>) {
        self.tempo_set = bpm.filter(|b| *b > 0.0);
        self.tempo = self.tempo_set.unwrap_or(DEFAULT_TEMPO);
        self.set_echo();
    }

    /// The tempo of an echo written as a note.
    pub fn tempo(&self) -> f32 {
        self.tempo
    }

    fn set_echo(&mut self) {
        let e = self.bank.echo;
        self.echo.set(e.seconds(self.tempo), e.feedback, e.damp);
    }

    /// The player's volume (D 12.11): `None` is the master (`volume`), a
    /// role the buses of that role (`volume_music`). 0 silences.
    pub fn set_volume(&mut self, role: Option<Role>, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        match role {
            None => self.master = v,
            Some(r) => self.player[r.index()] = v,
        }
    }

    /// `bus_volume(bus, to, fade)` (M 9.3): the logic's fader on `bus`
    /// glides to `to` (0..1) over `fade` seconds, on top of the bus's own
    /// `volume`.
    pub fn set_bus_volume(&mut self, bus: usize, to: f32, fade: f32) {
        let Some(f) = self.fader_to.get_mut(bus) else {
            return;
        };
        *f = to.clamp(0.0, 1.0);
        let samples = (fade.max(0.0) * RATE as f32).max(1.0);
        self.fader_step[bus] = (self.fader_to[bus] - self.fader[bus]).abs() / samples;
    }

    /// How much each bus is ducked now (1 is not at all).
    pub fn duck_gains(&self) -> [f32; BUSES] {
        self.duck_gain
    }

    /// The room around the listener (D 12.8, M 7.6): its reverb glides over
    /// `fade` samples, and the tail rings on. `None` is dry.
    pub fn set_room(&mut self, room: Option<usize>, fade: u32) {
        if room == self.room {
            return;
        }
        self.room = room;
        let to = match room.and_then(|i| self.bank.rooms.get(i)) {
            Some(r) => {
                self.reverb.set(self.wet.rt60, self.wet.damp, r.predelay);
                Wet {
                    level: r.reverb,
                    rt60: r.rt60(),
                    damp: r.damp,
                }
            }
            // a dry room keeps the last decay, so the tail fades as it was
            None => Wet {
                level: 0.0,
                ..self.wet
            },
        };
        if self.wet.level == 0.0 {
            // from silence the decay jumps at once: nothing rings yet
            self.wet = Wet { level: 0.0, ..to };
            self.reverb.set(
                to.rt60,
                to.damp,
                room.and_then(|i| self.bank.rooms.get(i))
                    .map_or(0.0, |r| r.predelay),
            );
        }
        self.wet_from = self.wet;
        self.wet_to = to;
        self.glide_len = fade.max(1);
        self.glide_left = self.glide_len;
    }

    /// The ambience (D 12.8): a loop effect that cross-fades in over `fade`
    /// samples while the one before fades out. The same effect goes on
    /// unbroken. `None` fades it out.
    pub fn set_ambience(&mut self, sfx: Option<usize>, fade: u32) {
        let now = self.ambience.and_then(|h| {
            self.voices
                .iter()
                .find(|v| v.active && v.handle == h.0 && !v.fading() && !v.old)
                .map(|v| v.sfx)
        });
        if now.is_some() && now == sfx {
            return;
        }
        if let Some(h) = self.ambience.take() {
            self.stop(h, fade);
        }
        if let Some(i) = sfx {
            let args = Play {
                fade_in: fade,
                ..Play::default()
            };
            self.ambience = self.play(i, args, 0);
        }
    }

    /// The music (D 12.1, M 9.3): song `i` of the bank starts `from_ms`
    /// into it and fades in over `fade` samples while the song before
    /// fades out. The song that plays goes on unbroken. `None` fades the
    /// music out. A song loops if it was declared `loop`.
    pub fn set_music(&mut self, song: Option<usize>, fade: u32, from_ms: u32) {
        self.change_music(Change {
            song,
            fade,
            from_ms,
            ..Change::default()
        });
    }

    /// As [`Engine::set_music`], but where the change says (D 12.12). A part
    /// of the suite that plays takes over there without a fade, by the
    /// suite's own rules. A part that plays once is an interruption: what
    /// the game's state chooses meanwhile waits for its end.
    pub fn change_music(&mut self, c: Change) {
        let song = c.song.filter(|&i| i < self.bank.songs.len());
        let part = song.and_then(|i| self.bank.songs[i].part);
        let passing = part.is_some_and(|(s, p)| self.bank.suites[s].parts[p].once());
        if c.state && self.interrupted() {
            self.home = song;
            return;
        }
        self.later = None;
        let now = self.players[self.music].on();
        match (self.seq, part) {
            (Some(q), Some((s, p))) if q.suite == s && now.is_some() => {
                let at = self.players[self.music].mds.position();
                if let Some(q) = &mut self.seq {
                    q.ask(&self.bank.suites[s], p, at, c.at);
                    if self.fill.is_some() && q.waits() {
                        // the one that plays leads there too
                        q.no_fill();
                    } else if let Some(k) = self.fill.take() {
                        // the change was called off
                        self.players[k].release();
                    }
                }
            }
            _ if now.is_some() && now == song => {}
            _ => {
                if let (Some(at), Some(i)) = (c.at, now) {
                    let left = self.until(i, at);
                    if left > 0 {
                        let c = Change {
                            song,
                            at: None,
                            ..c
                        };
                        self.later = Some((left, c));
                        return;
                    }
                }
                self.switch_song(song, c.fade, c.from_ms);
            }
        }
        if passing && !c.state {
            self.once = true;
        } else {
            self.home = song.filter(|_| !passing);
            self.once = false;
        }
    }

    /// The game's tension (`game … tension QUERY`, D 12.12), 0..100: the
    /// music's layers follow it, up on a beat and down between phrases.
    pub fn set_tension(&mut self, percent: f32) {
        self.tension.set(percent);
        if self.music().is_none() {
            self.tension.settle();
        }
    }

    /// The tension that the music's layers follow now.
    pub fn felt_tension(&self) -> f32 {
        self.tension.felt()
    }

    /// Does a part that the logic asked for once play, or wait to?
    fn interrupted(&self) -> bool {
        self.once && self.players[self.music].on().is_some()
    }

    /// Samples until the place in the music's song.
    fn until(&self, song: usize, at: At) -> u64 {
        let p = &self.players[self.music];
        let s = match self.seq {
            Some(q) => q.song(&self.bank.suites[q.suite]),
            None => &self.bank.songs[song].song,
        };
        let now = p.mds.position();
        suite::place(s, now, at) - now
    }

    /// The next of the music's players: a silent one, or the oldest that
    /// only rings out.
    fn free(&self) -> usize {
        let others = || (1..TURNS).map(|k| (self.music + k) % TURNS);
        others()
            .find(|&k| self.players[k].song.is_none())
            .or_else(|| others().find(|&k| Some(k) != self.fill))
            .unwrap_or((self.music + 1) % TURNS)
    }

    fn turn(&mut self) {
        self.music = self.free();
    }

    /// Begins the fill whose beat has come (D 12.12): it plays over the part
    /// up to the change.
    fn begin_fill(&mut self) {
        let now = self.players[self.music].mds.position();
        let Some(q) = self.seq else { return };
        let Some(f) = q.fill().filter(|f| f.at <= now) else {
            return;
        };
        let k = self.free();
        let s = &self.bank.suites[q.suite];
        let part = &s.parts[f.part];
        let (level, rise) = (
            self.players[self.music].level,
            self.players[self.music].rise,
        );
        let p = &mut self.players[k];
        // down to the millisecond, so that its beat is not left out
        let ms = ((f.from + now - f.at) * 1000 / RATE as u64) as u32;
        let file = (&part.files[0], part.layers[0]);
        p.start_file(&self.bank, part.song, file, 0, ms, false);
        (p.level, p.rise) = (level, rise);
        p.layer(&self.tension);
        p.let_go = Some(f.until.saturating_sub(now));
        self.fill = Some(k);
        if let Some(q) = &mut self.seq {
            q.no_fill();
        }
    }

    /// The song of the fill that plays, for `rlml audio --cue`.
    pub fn playing_fill(&self) -> Option<usize> {
        self.players[self.fill?].song
    }

    /// Cross-fades to another song or suite.
    fn switch_song(&mut self, song: Option<usize>, fade: u32, from_ms: u32) {
        if let Some(h) = self.music_sound.take() {
            self.stop(h, fade);
        }
        self.end_music(fade);
        let Some(i) = song else { return };
        self.turn();
        let s = &self.bank.songs[i];
        let looped = s.looped && s.part.is_none();
        self.seq = s.part.map(|(s, p)| Seq::new(s, p));
        let p = &mut self.players[self.music];
        p.start(&self.bank, i, fade, from_ms, looped);
        if let Some(q) = &self.seq {
            p.layers = q.layers(&self.bank.suites[q.suite]);
        }
        self.tension.settle();
        p.layer(&self.tension);
        self.find_beat(0);
        self.changed = self.clock;
    }

    /// Fades the song out that plays as the music, and a suite's file that
    /// has not let go yet.
    fn end_music(&mut self, fade: u32) {
        self.seq = None;
        self.fill = None;
        for (k, p) in self.players[..TURNS].iter_mut().enumerate() {
            if p.let_go.is_some() || (k == self.music && p.on().is_some()) {
                p.held = false;
                p.let_go = None;
                p.stop(fade);
            }
        }
    }

    /// Looks for the music's next beat, `after` samples from now or later.
    fn find_beat(&mut self, after: u64) {
        let p = &self.players[self.music];
        let now = p.mds.position();
        let song = p.on().and_then(|_| p.mds.song());
        self.beat = match song {
            Some(s) if !s.beats.is_empty() => (suite::place(s, now + after, At::Beat), now),
            _ => (u64::MAX, now),
        };
    }

    /// The layers follow the tension when a beat of the music begins.
    fn beats(&mut self) {
        let p = &self.players[self.music];
        let now = p.mds.position();
        if now < self.beat.1 {
            self.find_beat(0);
        }
        self.beat.1 = now;
        if now < self.beat.0 {
            return;
        }
        let p = &mut self.players[self.music];
        let phrase = p.song.and_then(|i| self.bank.songs.get(i));
        let phrase = phrase.map_or(PHRASE, |s| s.phrase);
        let what = (p.mds.song()).and_then(|s| suite::beat_at(s, self.beat.0, phrase));
        if let Some(what) = what {
            let was = self.tension.felt();
            self.tension.beat(what);
            if was != self.tension.felt() {
                p.layer(&self.tension);
            }
        }
        self.find_beat(1);
    }

    /// Samples until something changes in the music, at most `n`.
    fn music_step(&self, n: usize) -> usize {
        let mut left = n as u64;
        if let Some((wait, _)) = self.later {
            left = left.min(wait);
        }
        if let Some((wait, _)) = self.sting {
            left = left.min(wait);
        }
        for p in &self.players[..TURNS] {
            left = left.min(p.let_go.unwrap_or(left));
        }
        let now = self.players[self.music].mds.position();
        if let Some(at) = self.next_file() {
            left = left.min(at.0.saturating_sub(now));
        }
        if let Some(f) = self.seq.and_then(|q| q.fill()) {
            left = left.min(f.at.saturating_sub(now));
        }
        if self.beat.0 > now {
            left = left.min(self.beat.0 - now);
        }
        left as usize
    }

    /// The suite's next file: the sample of the current one where it
    /// starts, where its first bar is, and what it is.
    fn next_file(&self) -> Option<(u64, u64, Next)> {
        let q = self.seq?;
        let s = &self.bank.suites[q.suite];
        let (at, next) = q.next(s);
        let lead = match &next {
            Next::File(n) => suite::lead(n.song(s)),
            Next::Over => 0,
        };
        Some((at.saturating_sub(lead), at, next))
    }

    /// Makes the changes whose time has come.
    fn music_changes(&mut self) {
        if let Some((0, c)) = self.later {
            self.later = None;
            self.change_music(c);
        }
        for p in &mut self.players[..TURNS] {
            if p.let_go == Some(0) {
                p.release();
            }
        }
        self.begin_fill();
        // a file may be over at once when the change was late
        for _ in 0..4 {
            let now = self.players[self.music].mds.position();
            let Some((_, at, next)) = self.next_file().filter(|f| f.0 <= now) else {
                return;
            };
            let old = self.music;
            match next {
                Next::File(n) => {
                    let s = &self.bank.suites[n.suite];
                    let file = n.song(s).clone();
                    let i = s.parts[n.part].song;
                    let layers = n.layers(s);
                    // the pickup that would have begun before now
                    let late = (now + suite::lead(&file)).saturating_sub(at);
                    self.turn();
                    let (level, rise) = (self.players[old].level, self.players[old].rise);
                    let p = &mut self.players[self.music];
                    let ms = (late * 1000 / RATE as u64) as u32;
                    p.start_file(&self.bank, i, (&file, layers), 0, ms, false);
                    (p.level, p.rise) = (level, rise);
                    p.layer(&self.tension);
                    self.seq = Some(n);
                    self.fill = None;
                    self.players[old].let_go = Some(at.saturating_sub(now));
                    self.find_beat(0);
                    self.changed = self.clock;
                }
                Next::Over => {
                    self.seq = None;
                    self.players[old].release();
                    let home = self.home.filter(|_| self.once);
                    self.once = false;
                    if home.is_some() {
                        self.switch_song(home, 0, 0);
                    }
                }
            }
            if self.players[old].let_go == Some(0) {
                self.players[old].release();
            }
        }
    }

    /// Renders the songs to their buses, changing files to the sample.
    fn render_songs(&mut self, n: usize) {
        let mut done = 0;
        while done < n {
            self.music_changes();
            // after them: it hears the file that begins here
            if let Some((0, song)) = self.sting {
                self.sting = None;
                self.sting_now(song);
            }
            self.beats();
            let step = self.music_step(n - done).max(1);
            // a part that plays once keeps the mood it was asked for in
            if !self.interrupted() {
                self.tension.glide(step, self.tempo);
            }
            for p in &mut self.players[..TURNS] {
                if p.song.is_some() {
                    p.varying.follow(&p.layers, &mut p.mds, self.tension.mood());
                }
            }
            for p in &mut self.players {
                let b = p.bus;
                p.render(&mut self.buses[b][done..done + step]);
                if let Some(l) = &mut p.let_go {
                    *l = l.saturating_sub(step as u64);
                }
            }
            if let Some((l, _)) = &mut self.sting {
                *l = l.saturating_sub(step as u64);
            }
            if let Some((l, _)) = &mut self.later {
                *l = l.saturating_sub(step as u64);
            }
            done += step;
            self.clock += step as u64;
        }
        self.clock -= n as u64;
        // an echo written as a note follows the music (D 12.11)
        let p = &self.players[self.music];
        let bpm = p.on().and_then(|_| p.mds.song()).map(|s| s.tempo);
        let bpm = self.tempo_set.or(bpm).filter(|b| *b > 0.0);
        let bpm = bpm.unwrap_or(DEFAULT_TEMPO);
        if bpm != self.tempo {
            self.tempo = bpm;
            self.set_echo();
        }
    }

    /// The part of a suite that plays, its file in the part's list, and the
    /// clock when the file started, for `rlml audio --cue`.
    pub fn playing_file(&self) -> Option<(usize, usize, u64)> {
        let q = self.seq?;
        let song = self.bank.suites[q.suite].parts[q.part].song;
        Some((song, q.file, self.changed))
    }

    /// Does song `i` play? A suite does when any of its parts does.
    fn sounds(&self, i: usize) -> bool {
        let part_of = |on: usize| {
            let (Some(a), Some(b)) = (self.bank.songs.get(i), self.bank.songs.get(on)) else {
                return false;
            };
            match (a.part, b.part) {
                (Some((s, _)), Some((t, _))) => s == t && a.name == self.bank.suites[s].name,
                _ => false,
            }
        };
        // a stinger's tail rings on over music that comes back
        let over = |k: usize, p: &Player| {
            let length = p.mds.song().map_or(0, |s| s.length_ms as u64);
            k == STINGER && p.mds.position() >= length * RATE as u64 / 1000
        };
        (self.players.iter().enumerate())
            .filter(|(k, p)| !over(*k, p))
            .filter_map(|(_, p)| p.on())
            .any(|on| on == i || part_of(on))
    }

    /// Music that is a sound (D 12.8: `audio … loop`): it cross-fades as a
    /// song does, and the same sound goes on unbroken.
    pub fn set_music_sound(&mut self, sfx: Option<usize>, fade: u32) {
        let now = self.music_sound.and_then(|h| {
            self.voices
                .iter()
                .find(|v| v.active && v.handle == h.0 && !v.fading() && !v.old)
                .map(|v| v.sfx)
        });
        if now.is_some() && now == sfx {
            return;
        }
        if let Some(h) = self.music_sound.take() {
            self.stop(h, fade);
        }
        self.later = None;
        self.once = false;
        self.home = None;
        self.end_music(fade);
        if let Some(i) = sfx {
            let args = Play {
                fade_in: fade,
                ..Play::default()
            };
            self.music_sound = self.play(i, args, 0);
        }
    }

    /// A stinger: song `i` once over the music, cutting the one before.
    /// With `at` it waits for that place in the music, where its first bar
    /// begins; a later one takes a waiting one's place. Without music it
    /// plays at once.
    pub fn stinger(&mut self, song: usize, at: Option<At>) {
        self.sting = None;
        let music = self.players[self.music].on();
        if let (Some(at), Some(m), Some(s)) = (at, music, self.bank.songs.get(song)) {
            let left = self.until(m, at).saturating_sub(suite::lead(&s.song));
            if left > 0 {
                self.sting = Some((left, song));
                return;
            }
        }
        self.sting_now(song);
    }

    fn sting_now(&mut self, song: usize) {
        if let Some(s) = self.bank.songs.get(song) {
            let m = &self.players[self.music];
            // its version for the harmony there
            let fit = m.on().and_then(|_| {
                let file = m.mds.song()?;
                s.fit.as_ref()?.at(file, &s.song, m.mds.position())
            });
            let file = (fit.unwrap_or(&s.song), s.layers);
            self.players[STINGER].start_file(&self.bank, song, file, 0, 0, false);
            self.players[STINGER].held = false;
        }
    }

    /// The song that plays as the music, not fading out.
    pub fn music(&self) -> Option<usize> {
        self.players[self.music].on()
    }

    /// Whether any song sounds, the fading ones and the stinger too.
    pub fn songs_playing(&self) -> bool {
        self.players.iter().any(|p| p.song.is_some())
    }

    pub fn bank(&self) -> &Bank {
        &self.bank
    }

    /// Plays `bank` from the next sound on (M 5.7): what plays now plays
    /// out with the bank it started with, and the bank before that is cut
    /// short. `last` is the new bank's `gap` clock, one per effect. The
    /// room is chosen again, and the player's volumes are the new bank's.
    /// What it gives back goes: it is not dropped here, as this may run in
    /// the device's callback.
    pub fn swap_bank(&mut self, bank: Box<Bank>, last: Vec<Option<u64>>) -> Swapped {
        let mut cut = None;
        if self.old.is_some() {
            for v in &mut self.voices {
                if v.old {
                    v.active = false;
                    v.old = false;
                }
            }
            cut = self.old.take();
        }
        for v in &mut self.voices {
            if v.active {
                v.old = true;
            }
        }
        let was = std::mem::replace(&mut self.bank, bank);
        // the songs play on with what they hold; their names are looked up
        // in the new bank, for `duck` and for `set_music`
        for p in &mut self.players {
            let Some(name) = p.song.and_then(|i| was.songs.get(i)).map(|s| &s.name) else {
                continue;
            };
            match self.bank.songs.iter().position(|s| &s.name == name) {
                Some(i) => p.song = Some(i),
                // gone from the bank: it fades out, and names no song
                None => {
                    p.stop(RATE / 2);
                    p.song = Some(usize::MAX);
                }
            }
        }
        let new = |i: usize| {
            let name = &was.songs.get(i)?.name;
            self.bank.songs.iter().position(|s| &s.name == name)
        };
        self.home = self.home.and_then(new);
        self.later = self.later.map(|(left, c)| {
            let song = c.song.and_then(new);
            (left, Change { song, ..c })
        });
        if let Some(q) = self.seq {
            let old = &was.suites[q.suite];
            let place = |p: usize| self.bank.songs[new(old.parts[p].song)?].part;
            self.seq = place(q.part).map(|(s, p)| {
                let find = |k: usize| place(k).filter(|x| x.0 == s).map(|x| x.1);
                q.moved(s, p, &self.bank.suites[s], find)
            });
        }
        if self.voices.iter().any(|v| v.old) {
            self.old = Some(was);
        } else {
            cut = cut.or(Some(was));
        }
        let last = std::mem::replace(&mut self.last, last);
        self.room = None;
        self.master = self.bank.volume;
        self.player = self.bank.player;
        self.set_echo();
        Swapped { bank: cut, last }
    }

    /// Samples rendered so far.
    pub fn clock(&self) -> u64 {
        self.clock
    }

    pub fn active(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// Plays effect `sfx` after `delay` samples. `None` if `gap` or
    /// `priority` left it out.
    pub fn play(&mut self, sfx: usize, args: Play, delay: u32) -> Option<Handle> {
        self.play_as(sfx, args, delay, None)
    }

    /// As [`Engine::play`], under a handle the caller chose: the game's side
    /// of the device hands them out before the play reaches the circuit.
    /// Its handles have the top bit set, so they never meet the circuit's.
    pub fn play_as(
        &mut self,
        sfx: usize,
        args: Play,
        delay: u32,
        handle: Option<Handle>,
    ) -> Option<Handle> {
        let def = self.bank.sfx.get(sfx)?;
        let at = self.clock + delay as u64;
        let gap = (def.gap * RATE as f32) as u64;
        if let Some(last) = self.last[sfx]
            && gap > 0
            && at < last + gap
        {
            return None;
        }
        // `max`: the oldest of the same effect gives way
        if let Some(max) = def.max {
            let mut count = 0;
            let mut oldest: Option<(u64, usize)> = None;
            for (i, v) in self.voices.iter().enumerate() {
                if v.active && v.sfx == sfx && !v.fading() {
                    count += 1;
                    if oldest.is_none_or(|(b, _)| v.born < b) {
                        oldest = Some((v.born, i));
                    }
                }
            }
            if count >= max as usize
                && let Some((_, i)) = oldest
            {
                self.voices[i].stop(STEAL_FADE);
            }
        }
        let playing = self
            .voices
            .iter()
            .filter(|v| v.active && !v.fading())
            .count();
        if playing >= VOICES {
            // steal the lowest priority, then the oldest; never a higher one
            let (i, _) = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.active && !v.fading())
                .min_by_key(|(_, v)| (v.priority, v.born))?;
            if self.voices[i].priority > def.priority {
                return None;
            }
            self.voices[i].stop(STEAL_FADE);
        }
        let slot = match self.voices.iter().position(|v| !v.active) {
            Some(s) => s,
            // every spare slot is fading too: cut the oldest fade
            None => self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.fading())
                .min_by_key(|(_, v)| v.born)
                .map(|(i, _)| i)?,
        };
        self.last[sfx] = Some(at);
        self.plays += 1;
        let handle = match handle {
            Some(h) => h.0,
            None => {
                self.handles = (self.handles + 1) & !OWN_HANDLES;
                self.handles
            }
        };
        // each play draws from its own stream: seed and play counter
        let mut rng = Rng::new(self.seed ^ self.plays.wrapping_mul(0x9E37_79B9));
        let def = &self.bank.sfx[sfx];
        self.voices[slot].start(sfx, def, &mut rng, args, handle, at, delay, &self.bank);
        // a loop's events start at a random point of their first interval
        for (k, e) in def.events.iter().enumerate() {
            let first = e.every.at(rng.unit()) * rng.unit();
            self.voices[slot].events[k] = at + (first * RATE as f32) as u64;
        }
        Some(Handle(handle))
    }

    /// Stops a playing sound; `fade` in samples (at least 5 ms).
    /// Moves a playing sound's gain and pan, and filters it when `far`
    /// (M 7.6: a continuous sound follows its source).
    pub fn steer(&mut self, h: Handle, gain: f32, pan: f32, far: bool) {
        for v in &mut self.voices {
            if v.active && v.handle == h.0 {
                v.steer(gain, pan, far);
            }
        }
    }

    pub fn stop(&mut self, h: Handle, fade: u32) {
        for v in &mut self.voices {
            if v.active && v.handle == h.0 {
                v.stop(fade.max(STEAL_FADE));
            }
        }
        for s in &mut self.speech {
            if s.active() && s.handle == h.0 {
                s.stop(fade.max(STEAL_FADE));
            }
        }
    }

    pub fn playing(&self, h: Handle) -> bool {
        self.voices.iter().any(|v| v.active && v.handle == h.0)
            || self.speech.iter().any(|s| s.active() && s.handle == h.0)
    }

    /// Speaks a rendered line on `bus` (RLML-aanipiiri 7): the line before
    /// fades out over [`crate::speech::CUT_FADE`]. The caller keeps the
    /// samples too, so that the audio thread never frees them.
    pub fn speak_as(
        &mut self,
        pcm: std::sync::Arc<crate::sample::Pcm>,
        bus: usize,
        gain: f32,
        handle: Option<Handle>,
    ) -> Handle {
        let handle = match handle {
            Some(h) => h.0,
            None => {
                self.handles = (self.handles + 1) & !OWN_HANDLES;
                self.handles
            }
        };
        // the slot that is free, or the one fading, or the oldest
        let k = self
            .speech
            .iter()
            .position(|s| !s.active())
            .or_else(|| self.speech.iter().position(|s| s.fading()))
            .unwrap_or(0);
        for (j, s) in self.speech.iter_mut().enumerate() {
            if j != k {
                s.stop(crate::speech::CUT_FADE);
            }
        }
        self.speech[k].start(pcm, bus.min(BUSES - 1), gain, handle);
        Handle(handle)
    }

    /// Is a line speaking (not fading out)?
    pub fn speaking(&self) -> bool {
        self.speech.iter().any(|s| s.active() && !s.fading())
    }

    /// Renders interleaved stereo into `out` (L, R, L, R, …).
    pub fn render(&mut self, out: &mut [f32]) {
        for chunk in out.chunks_mut(CONTROL * 2) {
            let n = chunk.len() / 2;
            for b in &mut self.buses {
                b[..n].fill([0.0; 2]);
            }
            for s in &mut self.sends {
                s[..n].fill(0.0);
            }
            for v in &mut self.voices {
                if v.active {
                    let bank = match (&self.old, v.old) {
                        (Some(old), true) => old,
                        _ => &self.bank,
                    };
                    v.render(
                        &mut self.buses[v.bus][..n],
                        &mut self.sends[v.bus][..n],
                        &bank.sfx[v.sfx],
                        bank,
                        &mut self.rng,
                    );
                }
            }
            self.render_songs(n);
            for s in &mut self.speech {
                let b = s.bus;
                s.render(&mut self.buses[b][..n]);
            }
            self.glide_room(n);
            let from = self.duck_gain;
            let to = self.duck(n);
            let wet = self.wet.level;
            // each bus's gain at the block's two ends: ducking and the player
            let mut g0 = [0.0f32; BUSES];
            let mut g1 = [0.0f32; BUSES];
            for (k, bus) in self.bank.buses.iter().enumerate() {
                let r = bus.role.index();
                let was = self.fader[k];
                let step = self.fader_step[k] * n as f32;
                let want = self.fader_to[k];
                self.fader[k] = if (want - was).abs() <= step {
                    want
                } else {
                    was + step.copysign(want - was)
                };
                g0[k] = bus.volume * was * from[k] * self.player_was[r];
                g1[k] = bus.volume * self.fader[k] * to[k] * self.player[r];
            }
            let (m0, m1) = (self.master_was, self.master);
            self.master_was = m1;
            self.player_was = self.player;
            for (j, o) in chunk.chunks_mut(2).enumerate() {
                let t = (j + 1) as f32 / n as f32;
                let vol = m0 + (m1 - m0) * t;
                let (mut l, mut r, mut send, mut own) = (0.0, 0.0, 0.0, 0.0);
                let (mut el, mut er) = (0.0, 0.0);
                for (k, (b, bus)) in self.buses.iter().zip(&self.bank.buses).enumerate() {
                    // gain changes glide across the block
                    let g = g0[k] + (g1[k] - g0[k]) * t;
                    let (bl, br) = (b[j][0] * g, b[j][1] * g);
                    l += bl;
                    r += br;
                    send += (bl + br) * 0.5 * bus.reverb;
                    own += self.sends[k][j] * g;
                    el += bl * bus.echo;
                    er += br * bus.echo;
                }
                // the reverb runs on in a dry room, so its tail rings out
                let (wl, wr) = self.reverb.run((send * wet + own) * REVERB_SEND);
                let (xl, xr) = self.echo.run(el, er);
                let (l, r) = self.limiter.run((l + wl + xl) * vol, (r + wr + xr) * vol);
                o[0] = l;
                o[1] = r;
            }
            self.clock += n as u64;
            self.fire_events();
        }
    }

    /// Moves each `duck` rule one block towards what its source asks, and
    /// returns each bus's gain at the block's end (the rules multiply).
    fn duck(&mut self, n: usize) -> [f32; BUSES] {
        let mut gain = [1.0f32; BUSES];
        for (k, d) in self.bank.ducks.iter().enumerate() {
            let want = match d.source {
                DuckSource::Bus(b) => {
                    let peak = self.buses[b][..n]
                        .iter()
                        .fold(0.0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()))
                        * self.bank.buses[b].volume;
                    let db = 20.0 * peak.max(1e-9).log10();
                    ((db - DUCK_FULL + DUCK_RANGE) / DUCK_RANGE).clamp(0.0, 1.0)
                }
                DuckSource::Sfx(i) => {
                    let on = self
                        .voices
                        .iter()
                        .any(|v| v.active && !v.old && v.sfx == i && !v.fading() && v.wait == 0);
                    if on { 1.0 } else { 0.0 }
                }
                DuckSource::Song(i) => {
                    if self.sounds(i) {
                        1.0
                    } else {
                        0.0
                    }
                }
            };
            // a linear glide: `attack` from none to full, `release` back
            let now = self.ducking[k];
            let time = if want > now { d.attack } else { d.release };
            let step = n as f32 / (time * RATE as f32).max(1.0);
            self.ducking[k] = if want > now {
                (now + step).min(want)
            } else {
                (now - step).max(want)
            };
            let g = 1.0 - (1.0 - d.to) * self.ducking[k];
            for (b, out) in gain.iter_mut().enumerate() {
                if d.targets & (1 << b) != 0 {
                    *out *= g;
                }
            }
        }
        self.duck_gain = gain;
        gain
    }

    /// Moves the reverb one block towards the room it glides to.
    fn glide_room(&mut self, n: usize) {
        if self.glide_left == 0 {
            return;
        }
        self.glide_left = self.glide_left.saturating_sub(n as u32);
        let t = 1.0 - self.glide_left as f32 / self.glide_len as f32;
        let (a, b) = (self.wet_from, self.wet_to);
        let mix = |x: f32, y: f32| x + (y - x) * t;
        self.wet = Wet {
            level: mix(a.level, b.level),
            rt60: mix(a.rt60, b.rt60),
            damp: mix(a.damp, b.damp),
        };
        let pre = self
            .room
            .and_then(|i| self.bank.rooms.get(i))
            .map_or(0.0, |r| r.predelay);
        self.reverb.set(self.wet.rt60, self.wet.damp, pre);
    }

    /// Plays the `events:` that fall due by the clock.
    fn fire_events(&mut self) {
        let mut due = [(0usize, Play::default(), 0u32); EVENTS_PER_BLOCK];
        let mut n = 0;
        for v in &mut self.voices {
            // an old bank's events stop with it
            if !v.active || v.fading() || v.wait > 0 || v.old {
                continue;
            }
            let def = &self.bank.sfx[v.sfx];
            for (k, e) in def.events.iter().enumerate().take(MAX_EVENTS) {
                while v.events[k] <= self.clock && n < EVENTS_PER_BLOCK {
                    let mut u = || self.rng.unit();
                    let args = Play {
                        gain: e.gain.map_or(1.0, |g| g.at(u())),
                        pan: e.pan.map_or(0.0, |p| p.at(u())),
                        ..Play::default()
                    };
                    due[n] = (e.sfx, args, 0);
                    n += 1;
                    v.events[k] += (e.every.at(self.rng.unit()) * RATE as f32).max(1.0) as u64;
                }
            }
        }
        for &(sfx, args, delay) in &due[..n] {
            self.play(sfx, args, delay);
        }
    }

    /// Renders `seconds` of whatever plays, as `rlml audio` does for a loop.
    pub fn render_for(&mut self, seconds: f32) -> Vec<f32> {
        let frames = (seconds * RATE as f32) as usize;
        let mut out = vec![0.0f32; frames * 2];
        self.render(&mut out);
        out
    }

    /// Plays one effect and renders it until it ends (at most `max_sec`),
    /// as `rlml audio` does.
    pub fn render_one(&mut self, sfx: usize, max_sec: f32) -> Vec<f32> {
        self.play(sfx, Play::default(), 0);
        self.render_out(max_sec)
    }

    /// Plays song `i` once as the music and renders it until it ends (at
    /// most `max_sec`), as `rlml audio` does.
    pub fn render_song(&mut self, song: usize, max_sec: f32) -> Vec<f32> {
        if let Some(s) = self.bank.songs.get(song).and_then(|s| s.singing.as_ref()) {
            s.finish();
        }
        self.set_music(Some(song), 0, 0);
        self.players[self.music].mds.set_loop(None);
        let Some(q) = self.seq else {
            return self.render_out(max_sec);
        };
        // a suite's part: its files once
        let files = &self.bank.suites[q.suite].parts[q.part].files;
        let bars = |s: &Arc<midisidious::Song>| suite::end(s) - suite::lead(s);
        let all: u64 = suite::lead(&files[0]) + files.iter().map(bars).sum::<u64>();
        let sec = (all as f32 / RATE as f32).min(max_sec);
        let mut out = self.render_for(sec);
        self.seq = None;
        self.players[self.music].release();
        out.extend(self.render_out(max_sec));
        out
    }

    /// Renders until the voices and songs end and the tails ring out.
    fn render_out(&mut self, max_sec: f32) -> Vec<f32> {
        let mut out = vec![];
        let mut block = [0.0f32; 1024 * 2];
        let limit = (max_sec * RATE as f32) as u64;
        let mut tail: Option<u64> = None;
        loop {
            self.render(&mut block);
            out.extend_from_slice(&block);
            // the reverb and the echo ring for their decay after the voices
            if self.active() == 0 && !self.songs_playing() && tail.is_none() {
                let mut t = 0.0f32;
                let own = |s: &crate::bank::Sfx| s.layers.iter().any(|l| l.reverb.hi > 0.0);
                if self.wet.level > 0.0 || self.bank.sfx.iter().any(own) {
                    t = self.wet.rt60;
                }
                if self.bank.buses.iter().any(|b| b.echo > 0.0) {
                    let e = self.bank.echo;
                    // repeats until they are 60 dB down, and one more
                    let repeats = 3.0 / -e.feedback.max(0.01).log10();
                    t = t.max(e.seconds(self.tempo) * (repeats + 1.0));
                }
                tail = Some(self.clock + (t * RATE as f32) as u64);
            }
            let done =
                self.active() == 0 && !self.songs_playing() && tail.is_none_or(|t| self.clock >= t);
            // the limiter's lookahead still holds the end
            if done || self.clock >= limit {
                self.render(&mut block[..crate::dsp::LOOKAHEAD * 2 + 2]);
                out.extend_from_slice(&block[..crate::dsp::LOOKAHEAD * 2 + 2]);
                break;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    const SRC: &str = "bus 0 reverb 100%\nbus 1 echo 50%\nbus 2\n\n\
        duck 2 under 1 to 50% attack 10ms release 100ms\n\
        duck 1 under SFX.DRIP to 25% attack 10ms release 100ms\n\n\
        game G\n- echo 100ms feedback 50% damp 0%\n\n\
        room ROOM.CAVE reverb 80% size 35%\n\n\
        sfx AMB.A loop\n- noise low 300hz gain 30%\nevents:\n- SFX.DRIP every 200ms..300ms\n\n\
        sfx AMB.B loop\n- noise low 900hz gain 30%\n\n\
        sfx SFX.DRIP\n- sine 900hz env 4ms 50ms gain 10%\n\n\
        sfx SFX.TONE bus 1\n- sine 440hz env 1ms 5ms gain 50%\n\n\
        sfx SFX.LONG bus 1\n- sine 440hz env 1ms 400ms gain 50%\n\n\
        sfx SFX.HUM bus 2 loop\n- sine 220hz gain 20%\n";

    fn engine() -> Engine {
        let r = parse::read(SRC, false);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        Engine::new(r.bank, 3)
    }

    fn count(e: &Engine, name: &str) -> usize {
        let i = e.bank.find(name).unwrap();
        e.voices
            .iter()
            .filter(|v| v.active && !v.fading() && v.sfx == i)
            .count()
    }

    #[test]
    fn the_same_ambience_goes_on() {
        let mut e = engine();
        let a = e.bank.find("AMB.A");
        e.set_ambience(a, 1000);
        let h = e.ambience;
        e.render_for(0.1);
        e.set_ambience(a, 1000);
        assert_eq!(e.ambience, h);
        assert_eq!(count(&e, "AMB.A"), 1);
    }

    #[test]
    fn an_ambience_cross_fades() {
        let mut e = engine();
        e.set_ambience(e.bank.find("AMB.A"), 1000);
        e.render_for(0.1);
        e.set_ambience(e.bank.find("AMB.B"), 1000);
        assert_eq!((count(&e, "AMB.A"), count(&e, "AMB.B")), (0, 1));
        // the old one fades out over the fade, not at once
        assert!(e.voices.iter().any(|v| v.active && v.fading()));
        e.render_for(0.1);
        assert!(!e.voices.iter().any(|v| v.active && v.fading()));
        e.set_ambience(None, 1000);
        e.render_for(0.1);
        assert_eq!(e.active(), 0);
    }

    #[test]
    fn events_play_at_their_interval() {
        let mut e = engine();
        e.set_ambience(e.bank.find("AMB.A"), 0);
        let drip = e.bank.find("SFX.DRIP").unwrap();
        let mut plays = 0;
        let mut was = false;
        for _ in 0..(3 * RATE as usize / CONTROL) {
            let mut b = [0.0; CONTROL * 2];
            e.render(&mut b);
            let now = e.voices.iter().any(|v| v.active && v.sfx == drip);
            if now && !was {
                plays += 1;
            }
            was = now;
        }
        // every 200..300 ms for 3 s: about 12
        assert!((9..=15).contains(&plays), "{plays}");
    }

    #[test]
    fn the_tail_rings_into_a_dry_room() {
        let mut e = engine();
        e.set_room(e.bank.find_room("ROOM.CAVE"), 0);
        e.play(e.bank.find("SFX.DRIP").unwrap(), Play::default(), 0);
        e.render_for(0.1);
        e.set_room(None, (0.5 * RATE as f32) as u32);
        let tail = e.render_for(0.2);
        let energy: f32 = tail.iter().map(|x| x * x).sum();
        assert!(energy > 1e-6, "{energy}");
        e.render_for(2.0);
        let late: f32 = e.render_for(0.2).iter().map(|x| x * x).sum();
        assert!(late < 1e-9, "{late}");
    }

    #[test]
    fn the_echo_repeats_at_its_time() {
        let mut e = engine();
        e.play(e.bank.find("SFX.TONE").unwrap(), Play::default(), 0);
        let out = e.render_for(0.5);
        // the peak of each 100 ms after the first
        let peak = |k: usize| {
            out[k * 8820..(k + 1) * 8820]
                .iter()
                .fold(0.0f32, |m, x| m.max(x.abs()))
        };
        let (a, b, c) = (peak(0), peak(1), peak(2));
        // the first repeat at half the send (50 %), then halved by feedback
        assert!((b / a - 0.5).abs() < 0.05, "{a} {b}");
        assert!((c / b - 0.5).abs() < 0.05, "{b} {c}");
    }

    #[test]
    fn a_note_echo_follows_the_tempo() {
        let r = parse::read(
            "bus 1 echo 100%\n\nsfx SFX.T bus 1\n- sine 440hz env 1ms 5ms\n",
            false,
        );
        let mut e = Engine::new(r.bank, 1);
        // 3/16 at 120 bpm is 375 ms, at 60 bpm 750 ms
        for (bpm, at) in [(None, 0.375), (Some(60.0), 0.75)] {
            e.set_tempo(bpm);
            e.render_for(0.1);
            e.echo.settle();
            e.render_for(3.0);
            e.play(0, Play::default(), 0);
            let out = e.render_for(1.0);
            let mono: Vec<f32> = out.chunks(2).map(|c| c[0].abs()).collect();
            let late = (0.1 * RATE as f32) as usize;
            let i = late
                + mono[late..]
                    .iter()
                    .enumerate()
                    .fold((0, 0.0f32), |m, (i, &x)| if x > m.1 { (i, x) } else { m })
                    .0;
            let t = i as f32 / RATE as f32;
            assert!((t - at).abs() < 0.01, "{bpm:?}: {t}");
        }
    }

    #[test]
    fn a_bus_ducks_under_another() {
        let mut e = engine();
        e.set_ambience(e.bank.find("SFX.HUM"), 0);
        e.render_for(0.1);
        assert_eq!(e.duck_gains()[2], 1.0);
        // bus 1 plays: bus 2 goes down to 50 %, and SFX.DRIP not playing
        // leaves bus 1 as it is
        let tone = e.bank.find("SFX.LONG").unwrap();
        e.play(tone, Play::default(), 0);
        // past the 10 ms attack
        e.render_for(0.02);
        let g = e.duck_gains();
        assert!((g[2] - 0.5).abs() < 0.05 && g[1] == 1.0, "{g:?}");
        // the tone and its echo die away, and the ducking lets go
        e.render_for(2.0);
        assert!(e.duck_gains()[2] > 0.99);
    }

    #[test]
    fn a_sound_ducks_while_it_plays() {
        let mut e = engine();
        let drip = e.bank.find("SFX.DRIP").unwrap();
        e.play(drip, Play::default(), 0);
        e.render_for(0.02);
        assert!((e.duck_gains()[1] - 0.25).abs() < 0.01);
        // 100 ms of release after it ends
        e.render_for(0.1);
        let g = e.duck_gains()[1];
        assert!(g > 0.25 && g < 1.0, "{g}");
        e.render_for(0.1);
        assert_eq!(e.duck_gains()[1], 1.0);
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn a_curve_shapes_the_level() {
        // up for 100 ms, down for 100 ms
        let r = parse::read(
            "curve C length 200ms\n #\n###\n\nsfx S\n- sine 1khz env C gain 50%\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let mut e = Engine::new(r.bank, 1);
        e.play(0, Play::default(), 0);
        let out = e.render_for(0.3);
        // the peak of the 10 ms around `s`
        let at =
            |s: f32| peak(&out[((s - 0.005).max(0.0) * RATE as f32) as usize * 2..][..2 * 441]);
        assert!(at(0.0) < 0.1, "{}", at(0.0));
        assert!((at(0.05) - 0.27).abs() < 0.03, "{}", at(0.05));
        assert!((at(0.1) - 0.5).abs() < 0.03, "{}", at(0.1));
        assert!((at(0.15) - 0.27).abs() < 0.03, "{}", at(0.15));
        assert!(at(0.21) < 1e-4);
        assert_eq!(e.active(), 0);
    }

    #[test]
    fn a_curve_moves_the_cutoff() {
        // a 4 kHz tone through a low-pass at 8 kHz whose curve drops to 20 Hz
        let r = parse::read(
            "curve C length 200ms\n#\n##\n\nsfx S length 300ms\n- sine 4khz low 8khz cutoff C\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let mut e = Engine::new(r.bank, 1);
        e.play(0, Play::default(), 0);
        let out = e.render_for(0.3);
        let early = peak(&out[2 * 441..2 * 2205]);
        let late = peak(&out[2 * 11025..2 * 13230]);
        assert!(early > 0.8 && late < 0.01, "{early} {late}");
    }

    #[test]
    fn a_new_bank_plays_from_the_next_sound() {
        let a = parse::read("sfx S loop\n- sine 200hz gain 50%\n", false).bank;
        let b = parse::read("sfx S length 1s\n- sine 5khz gain 20%\n", false).bank;
        let mut e = Engine::new(a, 1);
        e.play(0, Play::default(), 0);
        e.render_for(0.05);
        let n = b.sfx.len();
        let gone = e.swap_bank(Box::new(b), vec![None; n]);
        assert!(gone.bank.is_none(), "the old bank still plays");
        // the loop plays on with its own bank
        assert!((peak(&e.render_for(0.05)) - 0.5).abs() < 0.02);
        e.play(0, Play::default(), 0);
        e.render_for(0.01);
        assert!(peak(&e.render_for(0.05)) > 0.55);
        assert_eq!(e.active(), 2);
        // the next swap cuts the oldest
        let c = parse::read("sfx S length 1s\n- sine 300hz\n", false).bank;
        let gone = e.swap_bank(Box::new(c), vec![None; 1]);
        assert!(gone.bank.is_some());
        assert_eq!(e.active(), 1);
    }

    #[test]
    fn a_steered_sound_follows() {
        let r = parse::read("sfx S loop\n- sine 300hz gain 50%\n", false);
        let mut e = Engine::new(r.bank, 1);
        let h = e.play(0, Play::default(), 0).unwrap();
        e.render_for(0.02);
        e.steer(h, 0.5, -1.0, false);
        let block = e.render_for(CONTROL as f32 / RATE as f32);
        // no step from one sample to the next
        let left: Vec<f32> = block.chunks(2).map(|c| c[0]).collect();
        assert!(left.windows(2).all(|w| (w[1] - w[0]).abs() < 0.05));
        // the limiter looks ahead: what it lets out lags a little
        e.render_for(0.02);
        let out = e.render_for(0.05);
        let (l, r) = out.chunks(2).fold((0.0f32, 0.0f32), |(l, r), c| {
            (l.max(c[0].abs()), r.max(c[1].abs()))
        });
        assert!((l - 0.25).abs() < 0.02 && r < 1e-3, "{l} {r}");
    }

    #[test]
    fn a_far_sound_loses_its_highs() {
        let r = parse::read(
            "sfx LO loop\n- sine 200hz gain 50%\n\nsfx HI loop\n- sine 5khz gain 50%\n",
            false,
        );
        let level = |sfx: usize, far: bool| {
            let mut e = Engine::new(r.bank.clone(), 1);
            e.play(
                sfx,
                Play {
                    far,
                    ..Play::default()
                },
                0,
            );
            e.render_for(0.05);
            peak(&e.render_for(0.05))
        };
        assert!((level(0, true) / level(0, false) - 1.0).abs() < 0.1);
        assert!(level(1, true) / level(1, false) < 0.1);
    }

    #[test]
    fn the_logic_fades_a_bus() {
        let r = parse::read(
            "bus 2 volume 80%\n\nsfx S bus 2 loop\n- sine 1khz gain 50%\n",
            false,
        );
        let mut e = Engine::new(r.bank, 1);
        e.play(0, Play::default(), 0);
        e.render_for(0.1);
        assert!((peak(&e.render_for(0.05)) - 0.4).abs() < 0.01);
        e.set_bus_volume(2, 0.5, 0.1);
        // halfway through the fade
        let mid = e.render_for(0.05);
        assert!((peak(&mid[mid.len() - 200..]) - 0.3).abs() < 0.02);
        e.render_for(0.06);
        assert!((peak(&e.render_for(0.05)) - 0.2).abs() < 0.01);
        e.set_bus_volume(2, 1.0, 0.0);
        e.render_for(0.01);
        assert!((peak(&e.render_for(0.05)) - 0.4).abs() < 0.01);
    }

    #[test]
    fn the_players_volumes_glide() {
        let r = parse::read(
            "bus 2 role music\n\nsettings\n- volume_music 50%\n\nsfx S bus 2 loop\n- sine 1khz gain 50%\n",
            false,
        );
        let mut e = Engine::new(r.bank, 1);
        e.play(0, Play::default(), 0);
        e.render_for(0.1);
        assert!((peak(&e.render_for(0.05)) - 0.25).abs() < 0.01);
        e.set_volume(Some(Role::Music), 1.0);
        let block = e.render_for(CONTROL as f32 / RATE as f32);
        // one block's glide: no step from one sample to the next
        let steps = block.chunks(2).map(|c| c[0]).collect::<Vec<_>>();
        assert!(steps.windows(2).all(|w| (w[1] - w[0]).abs() < 0.1));
        assert!((peak(&e.render_for(0.05)) - 0.5).abs() < 0.01);
        e.set_volume(None, 0.0);
        e.render_for(0.01);
        assert_eq!(peak(&e.render_for(0.05)), 0.0);
        // other roles are not touched
        e.set_volume(None, 1.0);
        e.set_volume(Some(Role::Sfx), 0.0);
        e.render_for(0.01);
        assert!(peak(&e.render_for(0.05)) > 0.49);
    }
}
