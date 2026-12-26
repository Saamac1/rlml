//! The circuit's definitions (D 12): effects and buses, indexed for the
//! audio thread. A bank is built once at load and never changes while it
//! plays; a reload builds a new one.

use crate::value::Var;
use std::collections::HashMap;

/// Most layers one effect has once `steps` are unrolled.
pub const MAX_LAYERS: usize = 16;
/// Number of buses (D 12.2).
pub const BUSES: usize = 16;
/// Most `events:` rows one effect has.
pub const MAX_EVENTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Sine,
    Triangle,
    Saw,
    Pulse,
    Noise(NoiseKind),
    /// `wave WAVE.X`: a drawn wave (an index of [`Bank::waves`]).
    Wave(usize),
    /// `sample SFX.X`: an `audio` sound (an index of [`Bank::samples`]).
    Sample(usize),
    /// `note INSTR …`: one note of a midisidious instrument (an index of
    /// [`Bank::notes`]).
    Note(usize),
}

/// The instrument a `note` layer names.
#[derive(Clone, Debug, PartialEq)]
pub enum NoteInstrument {
    /// An `instrument` block, by name until it is looked up.
    Named(String),
    /// `GM P`: General MIDI's program P (1–128).
    Gm(u8),
    /// `DRUMS` or `DRUMS.KIT`: the key picks the drum.
    Drums(Option<String>),
}

/// A `note` layer's note: `note INSTR KEY [vel V] [hold T]`.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteDef {
    pub from: NoteInstrument,
    /// `with KEY VALUE …`: settings over the instrument's own.
    pub with: Vec<(String, String)>,
    /// The instrument once it is looked up, and the other end of its
    /// ranges: each play draws every setting that differs.
    pub instrument: midisidious::Instrument,
    pub to: midisidious::Instrument,
    /// The lowest and highest MIDI key (60 is C4) a play draws, a whole
    /// key; a note in Hz (`C5`, `900..1800hz`) is the layer's pitch.
    pub key: u8,
    pub key_to: u8,
    pub vel: u8,
    pub vel_to: u8,
    /// How long the key is held before its release; by default 200 ms, and
    /// as long as a `loop` plays.
    pub hold: Option<Var>,
}

/// What an `instrument` was made of, for a `note` that adds settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recipe {
    pub program: Option<u8>,
    pub drums: bool,
    pub bank: Option<String>,
    pub keys: Vec<(String, String)>,
}

/// `instrument INSTR.X [program P] [bank B] [drums [KIT]]` (D 12.3):
/// midisidious's settings, by the keys of `.mid.cfg`.
#[derive(Clone, Debug, PartialEq)]
pub struct Instrument {
    pub name: String,
    pub instrument: midisidious::Instrument,
    /// The other end of its ranges (`release 0.3..0.6`).
    pub to: midisidious::Instrument,
    pub recipe: Recipe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseKind {
    White,
    Pink,
    Brown,
    /// A 15-bit LFSR in its short mode: a 93-step period, metallic.
    Metal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterKind {
    Low,
    High,
    Band,
    Notch,
}

/// A layer's pitch before modulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pitch {
    /// No pitch given: noise runs at the sample rate, tones at A4.
    None,
    /// A frequency or note in Hz (a range is drawn per play).
    Hz(Var),
    /// Semitones from the instrument's note (instruments, M 7.6).
    Semis(Var),
}

/// The target of `glide`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glide {
    Hz(Var),
    Semis(Var),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Env {
    /// No `env`: full level for the effect's `length`, or as long as a
    /// loop plays.
    Hold,
    /// `env A D`: rises linearly in A, falls exponentially 60 dB in D.
    Perc { attack: Var, decay: Var },
    /// `env A D S R`: the sustain lasts the effect's `length`.
    Adsr {
        attack: Var,
        decay: Var,
        sustain: Var,
        release: Var,
    },
    /// `env CURVE`: a drawn curve (the index of [`Bank::curves`]).
    Curve(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub kind: FilterKind,
    pub cutoff: Var,
    pub q: Var,
    /// `sweep F T`: the cutoff slides exponentially to F in T.
    pub sweep: Option<(Var, Var)>,
    /// `track P%`: cutoff follows the pitch, relative to C4.
    pub track: Var,
    /// `cutoff CURVE`: a drawn curve moves the cutoff from 20 Hz (0 %) to
    /// the filter's frequency (100 %), evenly in octaves.
    pub curve: Option<usize>,
}

/// An `audio` sound (D 12.1): decoded samples, and its loop.
#[derive(Clone, Debug)]
pub struct Sample {
    pub name: String,
    pub pcm: std::sync::Arc<crate::sample::Pcm>,
    pub stream: bool,
    /// `loop [from A [to B]]`: seconds; `to` is the end without it.
    pub looped: bool,
    pub loop_from: f32,
    pub loop_to: Option<f32>,
}

impl PartialEq for Sample {
    fn eq(&self, o: &Sample) -> bool {
        self.name == o.name
            && std::sync::Arc::ptr_eq(&self.pcm, &o.pcm)
            && (self.looped, self.loop_from, self.loop_to) == (o.looped, o.loop_from, o.loop_to)
    }
}

/// Most columns in a drawn curve.
pub const MAX_COLUMNS: usize = 1024;

/// `curve NIMI length AIKA` (D 12.6): one value per column, 0..1, spread
/// evenly from the start to `length`.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub name: String,
    /// Seconds.
    pub length: f32,
    pub points: Vec<f32>,
}

impl Curve {
    /// The value `sec` seconds in, linear between columns; after the end
    /// it stays at the last column.
    pub fn at(&self, sec: f32) -> f32 {
        let n = self.points.len();
        if n < 2 || self.length <= 0.0 {
            return self.points.first().copied().unwrap_or(0.0);
        }
        let x = (sec / self.length).clamp(0.0, 1.0) * (n - 1) as f32;
        let i = (x as usize).min(n - 2);
        let f = x - i as f32;
        self.points[i] + (self.points[i + 1] - self.points[i]) * f
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub source: Source,
    pub pitch: Pitch,
    /// `tune +3st`: a `note`'s offset from its key, in semitones.
    pub tune: Var,
    /// Pulse width 0.01..0.99.
    pub width: Var,
    pub glide: Option<(Glide, Var)>,
    /// Rate, depth in cents, start delay.
    pub vibrato: Option<(Var, Var, Var)>,
    /// `steps … loop`: semitone steps played in place, one per `step_time`.
    pub step_loop: Option<([i8; 16], u8, Var)>,
    pub pwm: Option<(Var, Var)>,
    /// Ratio and depth (modulation index, 100% = 1 radian).
    pub fm: Option<(Var, Var)>,
    pub ring: bool,
    pub sync: bool,
    pub drive: Var,
    pub filter: Option<Filter>,
    pub env: Env,
    pub gain: Var,
    pub pan: Var,
    pub delay: Var,
    /// `reverb P%`: the layer's own send to the reverb, on top of its
    /// bus's and whatever the room.
    pub reverb: Var,
    /// Rate and depth.
    pub lfo_gain: Option<(Var, Var)>,
    pub lfo_cutoff: Option<(Var, Var)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sfx {
    pub name: String,
    pub bus: usize,
    pub gain: Var,
    /// `pitch -4..4st`: moves every layer together, in semitones, drawn
    /// once a play, so the layers keep their intervals.
    pub pitch: Var,
    pub max: Option<u32>,
    pub gap: f32,
    pub priority: u8,
    pub length: Option<Var>,
    pub looped: bool,
    pub layers: Vec<Layer>,
    /// `events:` of a loop (D 12.8): effects played at random intervals.
    pub events: Vec<Event>,
}

/// An `events:` row: `- SFX every 2s..9s [pan P] [gain P]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The name as written; [`Event::sfx`] once the bank is read.
    pub name: String,
    pub sfx: usize,
    pub every: Var,
    pub pan: Option<Var>,
    pub gain: Option<Var>,
}

/// A room (D 12.8): how much reverb there is around the listener.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub name: String,
    /// The reverb's level.
    pub reverb: f32,
    /// 0..1: the decay time, from 0.2 s (0 %) to 3.4 s (100 %).
    pub size: f32,
    /// 0..1: how much faster the highs die.
    pub damp: f32,
    pub predelay: f32,
}

impl Room {
    /// The reverb's decay time in seconds.
    pub fn rt60(&self) -> f32 {
        0.2 + 3.2 * self.size
    }
}

/// A bus's kind for the player's volumes (D 12.2 `role`, D 12.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Role {
    #[default]
    Sfx,
    Music,
    Speech,
    Ambience,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Sfx, Role::Music, Role::Speech, Role::Ambience];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The word in `role` and after `volume_` in the player's settings.
    pub fn word(self) -> &'static str {
        match self {
            Role::Sfx => "sfx",
            Role::Music => "music",
            Role::Speech => "speech",
            Role::Ambience => "ambience",
        }
    }

    pub fn from_word(w: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.word() == w)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bus {
    pub volume: f32,
    pub role: Role,
    /// Send into the reverb (D 12.2, default 0 %).
    pub reverb: f32,
    /// Send into the echo (default 0 %).
    pub echo: f32,
}

impl Default for Bus {
    fn default() -> Bus {
        Bus {
            volume: 1.0,
            role: Role::Sfx,
            reverb: 0.0,
            echo: 0.0,
        }
    }
}

/// Most `duck` rules.
pub const MAX_DUCKS: usize = 16;

/// What a `duck` rule listens to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DuckSource {
    /// A bus: the ducking follows its level.
    Bus(usize),
    /// A sound: the ducking lasts while it plays.
    Sfx(usize),
    /// A song: the ducking lasts while it plays as music or a stinger.
    Song(usize),
}

/// `duck VÄYLÄT under LÄHDE to P% [attack AIKA] [release AIKA]` (D 12.2).
#[derive(Clone, Debug, PartialEq)]
pub struct Duck {
    /// The buses it ducks, one bit each.
    pub targets: u16,
    pub source: DuckSource,
    /// The source as written, until a sound's name is looked up.
    pub name: String,
    /// The gain at full ducking.
    pub to: f32,
    /// Seconds.
    pub attack: f32,
    pub release: f32,
}

/// The echo's time: seconds, or a fraction of a bar of four beats in the
/// song's tempo (`3/16`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EchoTime {
    Seconds(f32),
    Note(u32, u32),
}

/// The shared echo (`game`, `- echo 3/16 feedback 35% damp 40%`, D 12.11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Echo {
    pub time: EchoTime,
    pub feedback: f32,
    pub damp: f32,
}

impl Default for Echo {
    fn default() -> Echo {
        Echo {
            time: EchoTime::Note(3, 16),
            feedback: 0.35,
            damp: 0.4,
        }
    }
}

impl Echo {
    /// The echo's time in seconds at `bpm` beats a minute.
    pub fn seconds(&self, bpm: f32) -> f32 {
        match self.time {
            EchoTime::Seconds(s) => s,
            EchoTime::Note(n, d) => n as f32 / d as f32 * 4.0 * 60.0 / bpm.max(1.0),
        }
    }
}

/// What is spoken (`settings`, `- speech off|on|all`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speech {
    /// `off`: nothing.
    Off,
    /// `on`: a scene's `say` lines, in the speaker's voice.
    Say,
    /// `all`: also the log's messages, in the narrator's voice.
    All,
}

/// `voice NAME [base PRESET] [pitch HZ] …` (RLML-aanipiiri 7): a kuiskaaja
/// voice profile.
#[derive(Clone, Debug, PartialEq)]
pub struct VoiceDef {
    pub name: String,
    pub voice: kuiskaaja::Voice,
    /// The bus it speaks on; `None` is the first bus of role speech.
    pub bus: Option<usize>,
    pub gain: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bank {
    pub sfx: Vec<Sfx>,
    pub rooms: Vec<Room>,
    pub curves: Vec<Curve>,
    pub waves: Vec<crate::wave::Wave>,
    pub samples: Vec<Sample>,
    /// `midi` songs (D 12.1): midisidious plays them.
    pub songs: Vec<Song>,
    /// `suite`s: their parts are among the songs too.
    pub suites: Vec<crate::suite::Suite>,
    pub instruments: Vec<Instrument>,
    pub notes: Vec<NoteDef>,
    pub buses: [Bus; BUSES],
    pub ducks: Vec<Duck>,
    pub echo: Echo,
    /// Master volume (`settings`, `- volume 80%`).
    pub volume: f32,
    /// The player's volume for each [`Role`] (`- volume_music 60%`).
    pub player: [f32; 4],
    /// `- speech off|on|all` (D 12.11): what is spoken.
    pub speech: Speech,
    /// `voice` profiles (RLML-aanipiiri 7).
    pub voices: Vec<VoiceDef>,
    /// The voice that reads the log with `- speech all` (`- narrator NAME`),
    /// as written: [`Bank::find_voice`] finds it.
    pub narrator: String,
    index: HashMap<String, usize>,
}

impl Default for Bank {
    fn default() -> Bank {
        Bank {
            sfx: vec![],
            rooms: vec![],
            curves: vec![],
            waves: vec![],
            samples: vec![],
            songs: vec![],
            suites: vec![],
            instruments: vec![],
            notes: vec![],
            buses: [Bus::default(); BUSES],
            ducks: vec![],
            echo: Echo::default(),
            volume: 1.0,
            player: [1.0; 4],
            speech: Speech::Say,
            voices: vec![],
            narrator: "STD.VOICE.NARRATOR".into(),
            index: HashMap::new(),
        }
    }
}

/// `midi "FILE" as NAME [loop [from T]] [bus N] [gain P%] [bank B]` (D 12.1):
/// a MIDI song with midisidious's instruments.
#[derive(Clone, Debug)]
pub struct Song {
    pub name: String,
    /// The events and instruments, shared with the players that play it.
    pub song: std::sync::Arc<midisidious::Song>,
    pub bus: usize,
    pub gain: f32,
    pub looped: bool,
    /// Where a loop starts again (ms): `loop from`, the song's `loop`
    /// marker, or its start.
    pub loop_from: u32,
    /// `- sing VOICE`: kuiskaaja sings the file's lyrics (RLML-laulu).
    pub singing: Option<std::sync::Arc<crate::singing::Singing>>,
    /// `- layer "TRACK" from P%`: the tension from which each channel is
    /// heard. A suite's part has them file by file ([`crate::suite::Part`]).
    pub layers: crate::layers::Layers,
    /// `- phrase N`: bars in a phrase, after which a layer may go.
    pub phrase: u8,
    /// `- fit SONG`: as a stinger its notes follow that music's harmony.
    pub fit: Option<std::sync::Arc<crate::fit::Fit>>,
    /// The suite and its part, when the name is a suite's part or the suite
    /// itself, which is its first part.
    pub part: Option<(usize, usize)>,
}

impl PartialEq for Song {
    fn eq(&self, o: &Song) -> bool {
        self.name == o.name
            && std::sync::Arc::ptr_eq(&self.song, &o.song)
            && self.bus == o.bus
            && self.gain == o.gain
            && self.looped == o.looped
            && self.loop_from == o.loop_from
            && self.layers == o.layers
            && self.phrase == o.phrase
            && match (&self.fit, &o.fit) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && self.part == o.part
            && match (&self.singing, &o.singing) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
    }
}

impl Bank {
    /// Adds a song; a later one with the same name replaces it (D 4.5).
    pub fn add_song(&mut self, song: Song) -> usize {
        if let Some(i) = self.songs.iter().position(|s| s.name == song.name) {
            self.songs[i] = song;
            return i;
        }
        self.songs.push(song);
        self.songs.len() - 1
    }

    /// The song of a full name, or of a short name that only one ends with.
    pub fn find_song(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.songs.iter().position(|s| s.name == name) {
            return Some(i);
        }
        let suffix = format!(".{name}");
        let mut hits = self
            .songs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.name.ends_with(&suffix));
        let hit = hits.next()?;
        if hits.next().is_some() {
            None
        } else {
            Some(hit.0)
        }
    }

    /// Adds an effect; a later one with the same name replaces it (D 4.5).
    pub fn add(&mut self, sfx: Sfx) -> usize {
        if let Some(&i) = self.index.get(&sfx.name) {
            self.sfx[i] = sfx;
            return i;
        }
        self.index.insert(sfx.name.clone(), self.sfx.len());
        self.sfx.push(sfx);
        self.sfx.len() - 1
    }

    /// Adds a curve; a later one with the same name replaces it.
    pub fn add_curve(&mut self, curve: Curve) -> usize {
        if let Some(i) = self.curves.iter().position(|c| c.name == curve.name) {
            self.curves[i] = curve;
            return i;
        }
        self.curves.push(curve);
        self.curves.len() - 1
    }

    pub fn find_curve(&self, name: &str) -> Option<usize> {
        self.curves.iter().position(|c| c.name == name)
    }

    /// Adds a voice; a later one with the same name replaces it.
    pub fn add_voice(&mut self, v: VoiceDef) -> usize {
        if let Some(i) = self.voices.iter().position(|x| x.name == v.name) {
            self.voices[i] = v;
            return i;
        }
        self.voices.push(v);
        self.voices.len() - 1
    }

    /// The voice of a full name, or of a short name that only one ends with.
    pub fn find_voice(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.voices.iter().position(|v| v.name == name) {
            return Some(i);
        }
        let suffix = format!(".{name}");
        let mut hits = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.name.ends_with(&suffix));
        let hit = hits.next()?;
        hits.next().is_none().then_some(hit.0)
    }

    /// The bus a voice speaks on: its own, or the first of role speech.
    pub fn voice_bus(&self, v: &VoiceDef) -> usize {
        v.bus.unwrap_or_else(|| {
            self.buses
                .iter()
                .position(|b| b.role == Role::Speech)
                .unwrap_or(0)
        })
    }

    /// Adds a room; a later one with the same name replaces it.
    pub fn add_room(&mut self, room: Room) -> usize {
        if let Some(i) = self.rooms.iter().position(|r| r.name == room.name) {
            self.rooms[i] = room;
            return i;
        }
        self.rooms.push(room);
        self.rooms.len() - 1
    }

    /// The room of a full name, or of a short name that only one ends with.
    pub fn find_room(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.rooms.iter().position(|r| r.name == name) {
            return Some(i);
        }
        let suffix = format!(".{name}");
        let mut hits = self
            .rooms
            .iter()
            .enumerate()
            .filter(|(_, r)| r.name.ends_with(&suffix));
        let hit = hits.next()?;
        if hits.next().is_some() {
            None
        } else {
            Some(hit.0)
        }
    }

    /// The effect of a full name, or of a short name if only one full name
    /// ends with it.
    pub fn find(&self, name: &str) -> Option<usize> {
        if let Some(&i) = self.index.get(name) {
            return Some(i);
        }
        let suffix = format!(".{name}");
        let mut hits = self
            .sfx
            .iter()
            .enumerate()
            .filter(|(_, s)| s.name.ends_with(&suffix));
        let hit = hits.next()?;
        if hits.next().is_some() {
            None
        } else {
            Some(hit.0)
        }
    }

    /// Finds the effect by tile (D 12.5, M 7.2): `NAME.<tile>` from the
    /// most exact tile name towards its base, then `NAME`.
    pub fn find_by_tile(&self, name: &str, tile: &str) -> Option<usize> {
        let mut t = tile;
        loop {
            if let Some(i) = self.find(&format!("{name}.{t}")) {
                return Some(i);
            }
            match t.rfind('.') {
                Some(i) => t = &t[..i],
                None => return self.find(name),
            }
        }
    }
}
