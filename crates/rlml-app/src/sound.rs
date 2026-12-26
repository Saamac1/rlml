//! The game's sound for a sound circuit (M 7.6): the presentation's sound
//! calls and the world's heard sounds become cues, with their loudness and
//! pan worked out from the camera, and the room and ambience follow the
//! camera's cell. The app knows no circuit: the front end gives it a
//! [`SoundOut`] that plays the cues, and without one the game is silent
//! (`run`, the tests and the browser).

use rlml_core::model::{Kind, Model};
use rlml_core::rt::value::{EntityId, Pos, Value};
use rlml_core::rt::world::{Effect, World};
use rlml_core::syntax::RawBlock;

/// The cross-fade of the music (M 7.6).
pub const MUSIC_FADE: f32 = 2.0;

/// The fade of a room or ambience the camera's cell chose (M 7.6).
pub const PLACE_FADE: f32 = 1.2;

/// What the game asks of the circuit. Names are full names (D 4.4).
#[derive(Clone, Debug, PartialEq)]
pub enum Cue {
    /// `gain` 0..1 on top of the effect's own, `pan` −1..1 and `pitch`
    /// in semitones.
    Play {
        sound: String,
        gain: f32,
        pan: f32,
        pitch: f32,
        /// `play`'s handle, for `stop`; a heard sound has none.
        handle: Option<u64>,
        /// Heard at under half its level: its highs are filtered (M 7.6).
        far: bool,
    },
    /// `stop(h, fade)`: `fade` in seconds.
    Stop {
        handle: u64,
        fade: f32,
    },
    /// A playing sound's gain, pan and farness change: a continuous
    /// sound follows its source (M 7.6).
    Steer {
        handle: u64,
        gain: f32,
        pan: f32,
        far: bool,
    },
    /// A room and an ambience, `None` for none, gliding over `fade`
    /// seconds.
    Room(Option<String>, f32),
    Ambience(Option<String>, f32),
    /// The music that the game's state chooses (the place or the `music`
    /// query): a `midi` song, a suite's part or `None`, its fade and where
    /// it starts, in seconds.
    Music(Option<String>, f32, f32),
    /// The music that the logic's `music(…)` asks for. `at` is where it
    /// changes: `now`, `beat`, `bar` or `end` (D 12.12).
    MusicCall {
        name: Option<String>,
        fade: f32,
        from: f32,
        at: Option<String>,
    },
    /// The game's tension 0..100, which the music's layers follow
    /// (`game … tension QUERY`, D 12.12).
    Tension(u8),
    /// A song once over the music, and where in it: now, or `beat`, `bar`
    /// or `end`.
    Stinger(String, Option<String>),
    /// `bus_volume`: the bus, its level 0..1 and the fade in seconds.
    BusVolume {
        bus: usize,
        to: f32,
        fade: f32,
    },
    /// A line to speak (RLML-aanipiiri 7): a scene's `say` in the
    /// speaker's voice (`None` when it has none), or with `narrate` a
    /// message of the log in the narrator's.
    Say {
        text: String,
        voice: Option<String>,
        narrate: bool,
    },
    /// The player confirmed the `say` window: its line is cut.
    Hush,
    /// The player changed what is spoken (the `speech` action).
    Speech(SpeechMode),
}

/// What is spoken (D 12.11, `speech off|on|all`): the player turns it with
/// the engine action `speech`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SpeechMode {
    /// `on`: the speakers' lines (`say`, and `log` with a speaker).
    #[default]
    Speakers,
    /// `all`: also the log's other messages, in the narrator's voice.
    All,
    /// `off`: nothing; the lines still show.
    Off,
}

impl SpeechMode {
    pub fn from_word(w: &str) -> Option<SpeechMode> {
        Some(match w {
            "on" => SpeechMode::Speakers,
            "all" => SpeechMode::All,
            "off" => SpeechMode::Off,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            SpeechMode::Speakers => "on",
            SpeechMode::All => "all",
            SpeechMode::Off => "off",
        }
    }

    /// The next mode the `speech` action turns to.
    pub fn next(self) -> SpeechMode {
        match self {
            SpeechMode::Speakers => SpeechMode::All,
            SpeechMode::All => SpeechMode::Off,
            SpeechMode::Off => SpeechMode::Speakers,
        }
    }

    /// The text key that tells the player of the mode (STD 9), and the
    /// words without it.
    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            SpeechMode::Speakers => ("STD.SPEECH.ON", "speech: speakers"),
            SpeechMode::All => ("STD.SPEECH.ALL", "speech: speakers and narrator"),
            SpeechMode::Off => ("STD.SPEECH.OFF", "speech: off"),
        }
    }
}

/// Plays the cues: the front end's circuit.
pub trait SoundOut {
    fn cue(&mut self, cue: Cue);
    /// Reads the sounds again from `m`'s files (M 5.7): they change from
    /// the next sound on. An error keeps the sounds as they were.
    fn reload(&mut self, m: &Model) -> Result<(), String> {
        let _ = m;
        Ok(())
    }
    /// Called every frame: lines rendered meanwhile start (RLML-aanipiiri 7).
    fn tick(&mut self) {}
}

/// Keeps the cues, for tests.
#[derive(Debug, Default)]
pub struct Recorder(pub std::rc::Rc<std::cell::RefCell<Vec<Cue>>>);

impl SoundOut for Recorder {
    fn cue(&mut self, cue: Cue) {
        self.0.borrow_mut().push(cue);
    }
}

/// The app's sound: the circuit and what the place last chose.
#[derive(Default)]
pub struct Sound {
    pub out: Option<Box<dyn SoundOut>>,
    /// The room and ambience last sent, once anything was sent.
    room: Option<Option<String>>,
    ambience: Option<Option<String>>,
    music: Option<Option<String>>,
    /// The logic's `room(…)`, `ambience(…)` and `music(…)`: `Some` until
    /// it gives `none` (M 7.6).
    room_by_logic: Option<String>,
    ambience_by_logic: Option<String>,
    music_by_logic: Option<String>,
    /// `music(none)` was called: the place's music comes back at once, also
    /// over a part that plays once.
    music_freed: bool,
    /// What the output was last told of the game's tension.
    tension: u8,
    /// Continuous sources playing: the entity, its handle and how it was
    /// last heard (gain, pan, far).
    sources: Vec<(EntityId, u64, (f32, f32, bool))>,
    /// When the sources were last heard: the game's time and the ear.
    heard_at: Option<(i64, Pos)>,
    handles: u64,
    /// Where cues go while a frame's sounds are taken: not to the circuit.
    hold: Option<Vec<Cue>>,
    /// The log's entries already spoken or passed over; `None` until the
    /// next [`Sound::speak`] passes over what is there.
    said: Option<usize>,
    /// The `say` window was open at the last [`Sound::speak`].
    in_say: bool,
}

/// The bit of the handles the app gives continuous sounds; `play`'s have
/// `SOUND_HANDLE`.
pub const SOURCE_HANDLE: u64 = 1 << 61;

/// The fade of a continuous sound no one hears any more.
pub const SOURCE_FADE: f32 = 0.3;

/// Where the camera is, for loudness and pan: the cell it follows and
/// half the width of the map's area in cells.
#[derive(Clone, Copy, Debug)]
pub struct Ear {
    pub at: Pos,
    pub half_width: f32,
}

impl Sound {
    /// Clears what was sent: a new game or a loaded one sends the place's
    /// room and ambience again, and the logic's choices are gone (M 7.6).
    pub fn reset(&mut self) {
        for (_, handle, _) in std::mem::take(&mut self.sources) {
            self.send(Cue::Stop {
                handle,
                fade: SOURCE_FADE,
            });
        }
        self.heard_at = None;
        self.room = None;
        self.ambience = None;
        self.music = None;
        self.tension(0);
        self.room_by_logic = None;
        self.ambience_by_logic = None;
        self.music_by_logic = None;
        self.music_freed = false;
        self.said = None;
        self.in_say = false;
    }

    /// The player's speech mode goes to the circuit.
    pub fn set_speech(&mut self, mode: SpeechMode) {
        self.send(Cue::Speech(mode));
    }

    /// Starts speaking from the log's `n`-th entry: a new game's first
    /// messages are read, a loaded game's old ones are not.
    pub fn said_up_to(&mut self, n: usize) {
        self.said = Some(n);
    }

    /// Speech (RLML-aanipiiri 7), every frame: a new `say` line in its
    /// window, and a new message logged with a `speaker`, are spoken in the
    /// speaker's `voice`; the log's other new messages in the narrator's
    /// (the circuit's `speech` setting decides which it speaks).
    /// Confirming the window cuts its line, and a line skipped past
    /// (RS 9.8) is not spoken.
    pub fn speak(&mut self, w: &World, lang: &str) {
        if self.out.is_none() {
            return;
        }
        let said = self.said.unwrap_or(w.log.len()).min(w.log.len());
        let window = match &w.pause {
            Some(rlml_core::rt::world::Pause::Say { key, speaker, .. }) => Some((key, *speaker)),
            _ => None,
        };
        if self.in_say && window.is_none() {
            self.send(Cue::Hush);
        }
        self.in_say = window.is_some();
        let voice_of = |e: EntityId| match w.s.get(e).get("voice").and_then(|c| c.get("voice")) {
            Some(Value::Name(n)) => Some(n.clone()),
            _ => None,
        };
        for entry in &w.log[said..] {
            if !entry.speech {
                // `log(…, speaker: e)`: a speaker with a voice says it, from
                // the text's speech mark on; the others the narrator reads
                let speaker = entry.args.iter().find_map(|(n, v)| match v {
                    Value::Entity(e) if n == "speaker" => Some(*e),
                    _ => None,
                });
                match speaker.and_then(voice_of) {
                    Some(voice) => self.send(Cue::Say {
                        text: w.spoken_text(lang, &entry.key, &entry.args),
                        voice: Some(voice),
                        narrate: false,
                    }),
                    None => self.send(Cue::Say {
                        text: w.text(lang, &entry.key, &entry.args),
                        voice: None,
                        narrate: true,
                    }),
                }
                continue;
            }
            let Some((key, speaker)) = window else {
                continue;
            };
            if *key != entry.key {
                continue;
            }
            self.send(Cue::Say {
                text: w.spoken_text(lang, &entry.key, &entry.args),
                voice: speaker.and_then(voice_of),
                narrate: false,
            });
        }
        self.said = Some(w.log.len());
        if let Some(out) = &mut self.out {
            out.tick();
        }
    }

    /// Turns one presentation call into cues. Calls that are not sound
    /// are left to the app; `true` when this took it.
    pub fn effect(&mut self, m: &Model, w: &World, ear: Option<Ear>, e: &Effect) -> bool {
        let arg = |name: &str, i: usize| {
            e.args
                .iter()
                .find(|(n, _)| n.as_deref() == Some(name))
                .or_else(|| e.args.get(i).filter(|(n, _)| n.is_none()))
                .map(|(_, v)| v.clone())
        };
        let game = Game::of(m);
        match e.call.as_str() {
            "play" => {
                let Some(Value::Name(sound)) = arg("sound", 0) else {
                    return true;
                };
                let mut gain = percent(arg("gain", 2)).unwrap_or(1.0);
                let mut pan = 0.0;
                let at = arg("at", 1).and_then(|v| first_cell(w, &v));
                // `by: tile`: the variant for the place's tile (D 12.7)
                let sound = match (arg("by", 4), at) {
                    (Some(Value::Text(t)), Some(at)) if t == "tile" => {
                        by_tile_variant(m, w, &sound, &sound, at)
                    }
                    _ => sound,
                };
                if let Some(at) = at
                    && let Some(ear) = ear
                {
                    // a cell away is one level under the source (M 7.6)
                    let d = at.distance(ear.at);
                    if d == i64::MAX {
                        return true;
                    }
                    gain *= game.falloff.powi(d.min(64) as i32);
                    pan = game.pan(at, ear);
                }
                let pitch = arg("pitch", 3).and_then(|v| v.as_number()).unwrap_or(0) as f32;
                let handle = match arg("handle", usize::MAX) {
                    Some(Value::Handle(h)) => Some(h),
                    _ => None,
                };
                self.send(Cue::Play {
                    sound,
                    gain,
                    pan,
                    pitch,
                    handle,
                    far: false,
                });
            }
            // a world sound the players hear plays its kind's `effect`
            "heard" => {
                let (Some(Value::Name(kind)), Some(Value::Pos(at))) =
                    (arg("kind", 0), arg("at", 1))
                else {
                    return true;
                };
                let Some(sound) = effect_at(m, w, &kind, at) else {
                    return true;
                };
                let heard = arg("heard", 2).and_then(|v| v.as_number()).unwrap_or(0);
                let level = arg("level", 3).and_then(|v| v.as_number()).unwrap_or(0);
                let gain = game.falloff.powi((level - heard).clamp(0, 64) as i32);
                let pan = ear.map_or(0.0, |ear| game.pan(at, ear));
                self.send(Cue::Play {
                    sound,
                    gain,
                    pan,
                    pitch: 0.0,
                    handle: None,
                    far: heard * 2 < level,
                });
            }
            "room" | "ambience" => {
                let name = match arg(if e.call == "room" { "r" } else { "a" }, 0) {
                    Some(Value::Name(n)) => Some(n),
                    _ => None,
                };
                let fade = seconds(arg("fade", 1)).unwrap_or(PLACE_FADE);
                if e.call == "room" {
                    self.room_by_logic = name.clone();
                    // `none` gives the place back; the next place check
                    // sends it
                    if name.is_some() {
                        self.room = Some(name.clone());
                        self.send(Cue::Room(name, fade));
                    } else {
                        self.room = None;
                    }
                } else {
                    self.ambience_by_logic = name.clone();
                    if name.is_some() {
                        self.ambience = Some(name.clone());
                        self.send(Cue::Ambience(name, fade));
                    } else {
                        self.ambience = None;
                    }
                }
            }
            "music" => {
                let name = match arg("song", 0) {
                    Some(Value::Name(n)) => Some(n),
                    _ => None,
                };
                let fade = seconds(arg("fade", 1)).unwrap_or(MUSIC_FADE);
                let from = seconds(arg("from", 2)).unwrap_or(0.0);
                let at = match arg("at", 3) {
                    Some(Value::Text(t)) => Some(t),
                    _ => None,
                };
                // a part that plays once gives the music back by itself
                let once = name.as_ref().is_some_and(|n| m.plays_once(n));
                if !once {
                    self.music_by_logic = name.clone();
                    // `none` gives the place's music back
                    self.music = name.clone().map(Some);
                    self.music_freed = name.is_none();
                }
                if name.is_some() {
                    self.send(Cue::MusicCall {
                        name,
                        fade,
                        from,
                        at,
                    });
                }
            }
            "stinger" => {
                if let Some(Value::Name(n)) = arg("song", 0) {
                    let at = match arg("at", 1) {
                        Some(Value::Text(t)) => Some(t),
                        _ => None,
                    };
                    self.send(Cue::Stinger(n, at));
                }
            }
            "stop" => {
                if let Some(Value::Handle(handle)) = arg("h", 0) {
                    let fade = seconds(arg("fade", 1)).unwrap_or(0.0);
                    self.send(Cue::Stop { handle, fade });
                }
            }
            "bus_volume" => {
                let bus = arg("bus", 0).and_then(|v| v.as_number()).unwrap_or(-1);
                let to = percent(arg("to", 1)).unwrap_or(1.0);
                let fade = seconds(arg("fade", 2)).unwrap_or(0.0);
                if (0..16).contains(&bus) {
                    self.send(Cue::BusVolume {
                        bus: bus as usize,
                        to,
                        fade,
                    });
                }
            }
            _ => return false,
        }
        true
    }

    /// The room, ambience and music of the camera's cell: the most
    /// specific area that gives one, otherwise the map; the logic's own
    /// choice wins, and for the music then `by_query`, what the `game`
    /// block's `music` query gave (M 7.6, D 12.8). Sends what changed.
    pub fn place(&mut self, m: &Model, w: &World, at: Option<Pos>, by_query: Option<String>) {
        if self.out.is_none() {
            return;
        }
        let pick = |word: &str| {
            let at = at?;
            let map = &w.s.maps.get(at.map)?.name;
            place_word(m, map, (at.x, at.y), word)
        };
        let room = self.room_by_logic.clone().or_else(|| pick("room"));
        let ambience = self.ambience_by_logic.clone().or_else(|| pick("ambience"));
        if self.room.as_ref() != Some(&room) {
            self.room = Some(room.clone());
            self.send(Cue::Room(room, PLACE_FADE));
        }
        if self.ambience.as_ref() != Some(&ambience) {
            self.ambience = Some(ambience.clone());
            self.send(Cue::Ambience(ambience, PLACE_FADE));
        }
        let music = self
            .music_by_logic
            .clone()
            .or(by_query)
            .or_else(|| pick("music"));
        if self.music.as_ref() != Some(&music) {
            self.music = Some(music.clone());
            let freed = std::mem::take(&mut self.music_freed);
            self.send(if freed {
                Cue::MusicCall {
                    name: music,
                    fade: MUSIC_FADE,
                    from: 0.0,
                    at: None,
                }
            } else {
                Cue::Music(music, MUSIC_FADE, 0.0)
            });
        }
    }

    /// The game's tension, 0 with no `tension` query. Sent when it changes.
    pub fn tension(&mut self, percent: u8) {
        if self.out.is_some() && self.tension != percent {
            self.tension = percent;
            self.send(Cue::Tension(percent));
        }
    }

    /// Continuous sounds (M 6.8, M 7.6): every entity with a `sound`
    /// component on the ear's map plays its kind's `effect` while the
    /// players hear it, with its loudness and pan following, and stops
    /// when they no longer do. Worked out again when the game's time or the
    /// ear moves.
    pub fn follow(&mut self, m: &Model, w: &World, ear: Option<Ear>) {
        if self.out.is_none() {
            return;
        }
        let key = ear.map(|e| (w.s.game.time, e.at));
        if key == self.heard_at {
            return;
        }
        self.heard_at = key;
        let game = Game::of(m);
        let mut now: Vec<(EntityId, String, (f32, f32, bool))> = vec![];
        if let Some(ear) = ear {
            for e in w.s.entities_on(ear.at.map) {
                let Some(Value::Name(kind)) =
                    w.s.get(e).get("sound").and_then(|c| c.get("kind")).cloned()
                else {
                    continue;
                };
                let Some(at) = w.s.at(e) else { continue };
                let Some((heard, level)) = w.heard_by_players(at, &kind) else {
                    continue;
                };
                let Some(effect) = effect_at(m, w, &kind, at) else {
                    continue;
                };
                let gain = game.falloff.powi((level - heard).clamp(0, 64) as i32);
                now.push((e, effect, (gain, game.pan(at, ear), heard * 2 < level)));
            }
        }
        // sources no one hears stop
        let gone: Vec<u64> = self
            .sources
            .iter()
            .filter(|(e, ..)| !now.iter().any(|(n, ..)| n == e))
            .map(|(_, h, _)| *h)
            .collect();
        self.sources
            .retain(|(e, ..)| now.iter().any(|(n, ..)| n == e));
        for handle in gone {
            self.send(Cue::Stop {
                handle,
                fade: SOURCE_FADE,
            });
        }
        for (e, sound, heard) in now {
            match self.sources.iter().position(|(s, ..)| *s == e) {
                Some(k) if self.sources[k].2 == heard => {}
                Some(k) => {
                    self.sources[k].2 = heard;
                    let handle = self.sources[k].1;
                    self.send(Cue::Steer {
                        handle,
                        gain: heard.0,
                        pan: heard.1,
                        far: heard.2,
                    });
                }
                None => {
                    self.handles += 1;
                    let handle = SOURCE_HANDLE | self.handles;
                    self.sources.push((e, handle, heard));
                    self.send(Cue::Play {
                        sound,
                        gain: heard.0,
                        pan: heard.1,
                        pitch: 0.0,
                        handle: Some(handle),
                        far: heard.2,
                    });
                }
            }
        }
    }

    /// [`Sound::effect`], with the cues kept in `into` for later.
    pub fn hold_effect(
        &mut self,
        m: &Model,
        w: &World,
        ear: Option<Ear>,
        e: &Effect,
        into: &mut Vec<Cue>,
    ) -> bool {
        self.hold = Some(std::mem::take(into));
        let took = self.effect(m, w, ear, e);
        *into = self.hold.take().unwrap_or_default();
        took
    }

    /// Sends cues kept with [`Sound::hold_effect`].
    pub fn play(&mut self, cues: Vec<Cue>) {
        for c in cues {
            self.send(c);
        }
    }

    fn send(&mut self, c: Cue) {
        if let Some(held) = &mut self.hold {
            held.push(c);
            return;
        }
        if let Some(out) = &mut self.out {
            out.cue(c);
        }
    }
}

/// The `game` block's sound fields (D 12.11).
struct Game {
    falloff: f32,
    pan_width: f32,
}

impl Game {
    fn of(m: &Model) -> Game {
        let field = |key: &str, default: f32| {
            m.named_game()
                .and_then(|g| g.items.iter().find(|i| i.key() == key))
                .and_then(|i| i.word(1))
                .and_then(|w| w.strip_suffix('%'))
                .and_then(|w| w.parse::<f32>().ok())
                .map_or(default, |p| (p / 100.0).clamp(0.0, 1.0))
        };
        Game {
            falloff: field("falloff", 0.8),
            pan_width: field("pan_width", 0.6),
        }
    }

    /// The source's distance across from the camera over half the map's
    /// area, narrowed by `pan_width` (M 7.6).
    fn pan(&self, at: Pos, ear: Ear) -> f32 {
        if at.map != ear.at.map || ear.half_width <= 0.0 {
            return 0.0;
        }
        let dx = (at.x - ear.at.x) as f32 / ear.half_width;
        dx.clamp(-1.0, 1.0) * self.pan_width
    }
}

fn percent(v: Option<Value>) -> Option<f32> {
    match v? {
        Value::Percent(p) => Some((p as f32 / 100.0).max(0.0)),
        Value::Number(n) => Some((n as f32 / 100.0).max(0.0)),
        _ => None,
    }
}

fn seconds(v: Option<Value>) -> Option<f32> {
    match v? {
        Value::Time(ms) => Some(ms as f32 / 1000.0),
        _ => None,
    }
}

fn first_cell(w: &World, v: &Value) -> Option<Pos> {
    match v {
        Value::Pos(p) => Some(*p),
        Value::Entity(e) => w.s.outer_at(*e),
        Value::Area(a) => a.cells().first().copied(),
        Value::List(l) => l.iter().find_map(|x| first_cell(w, x)),
        _ => None,
    }
}

/// A sound kind's `effect` at `at` (D 12.3, D 12.7): with `by tile`, the
/// variant for the cell's visible tile.
pub fn effect_at(m: &Model, w: &World, kind: &str, at: Pos) -> Option<String> {
    let (effect, by_tile) = effect_row(m, kind)?;
    Some(if by_tile {
        by_tile_variant(m, w, &effect, kind, at)
    } else {
        effect
    })
}

/// A sound kind's `effect` from its `sounds` rows (D 12.3), as a full
/// name: the last row that gives one, so an `override` wins.
pub fn effect_of(m: &Model, kind: &str) -> Option<String> {
    effect_row(m, kind).map(|(e, _)| e)
}

/// The variant of `sound` for the visible tile at `at` (D 12.7): the
/// tile's `effect KIND SOUND` from its most specific name to its base
/// name, then `SOUND.<tile>` the same way, then `sound` itself. `kind` is
/// the world sound's kind, or for `play` the sound's own name.
pub fn by_tile_variant(m: &Model, w: &World, sound: &str, kind: &str, at: Pos) -> String {
    let Some(map) = w.s.maps.get(at.map) else {
        return sound.to_string();
    };
    // the visible tile is the topmost layer that is not empty (D 9.4)
    let Some(tile) = (0..map.layers.len().max(1))
        .rev()
        .find_map(|l| map.tile(l, at.x, at.y))
    else {
        return sound.to_string();
    };
    let names: Vec<&str> =
        std::iter::successors(Some(tile), |t| t.rsplit_once('.').map(|(a, _)| a)).collect();
    let full = |ns: Option<&str>, n: &str| m.resolve(ns, n).ok().map(|d| d.full.clone());
    for name in &names {
        for (_, row) in m.section_rows("tiles") {
            let (_, row) = row.marker();
            if full(row.namespace.as_deref(), row.key()).as_deref() != Some(*name)
                && row.key() != *name
            {
                continue;
            }
            for (i, t) in row.tokens.iter().enumerate() {
                if t.is("effect")
                    && let (Some(k), Some(v)) = (row.word(i + 1), row.word(i + 2))
                    && full(row.namespace.as_deref(), k).as_deref() == Some(kind)
                    && let Ok(d) = m.resolve_kind(row.namespace.as_deref(), v, &[Kind::Sfx])
                {
                    return d.full.clone();
                }
            }
        }
    }
    for name in &names {
        let variant = format!("{sound}.{name}");
        if m.kind(&variant) == Some(Kind::Sfx) {
            return variant;
        }
    }
    sound.to_string()
}

/// A kind's `effect` and whether it is written `by tile`.
fn effect_row(m: &Model, kind: &str) -> Option<(String, bool)> {
    let mut found = None;
    for (_, row) in m.section_rows("sounds") {
        let (_, row) = row.marker();
        let Ok(def) = m.resolve(row.namespace.as_deref(), row.key()) else {
            continue;
        };
        if def.full != kind {
            continue;
        }
        let at = row.tokens.iter().position(|t| t.is("effect"));
        if let Some(i) = at
            && let Some(name) = row.word(i + 1)
            && let Ok(d) = m.resolve_kind(row.namespace.as_deref(), name, &[Kind::Sfx])
        {
            let by_tile = row.word(i + 2) == Some("by") && row.word(i + 3) == Some("tile");
            found = Some((d.full.clone(), by_tile));
        }
    }
    found
}

/// `word NAME` of the cell `(x, y)` on map `map`: the smallest `areas:`
/// row around the cell that gives it, otherwise the map header's, then the
/// header of the map it extends (D 8.1, D 8.11).
pub fn place_word(m: &Model, map: &str, (x, y): (i32, i32), word: &str) -> Option<String> {
    let mut name = map.to_string();
    for _ in 0..16 {
        let b: &RawBlock = m.defs.get(&name)?.block()?;
        let mut best: Option<(i64, String)> = None;
        for row in b
            .subs
            .iter()
            .filter(|s| s.name == "areas")
            .flat_map(|s| &s.items)
        {
            let Some(found) = row
                .tokens
                .iter()
                .position(|t| t.is(word))
                .and_then(|i| row.word(i + 1))
            else {
                continue;
            };
            let Some((x0, y0, w, h)) = area_rect(row) else {
                continue;
            };
            if x >= x0 && x < x0 + w && y >= y0 && y < y0 + h {
                let size = i64::from(w) * i64::from(h);
                if best.as_ref().is_none_or(|(s, _)| size < *s) {
                    best = Some((size, found.to_string()));
                }
            }
        }
        let ns = b.namespace.as_deref();
        let full = |n: &str| m.resolve(ns, n).ok().map(|d| d.full.clone());
        if let Some((_, n)) = best {
            return full(&n);
        }
        if let Some(n) = b.arg_after(word) {
            return full(n);
        }
        let base = b.arg_after("extends")?;
        name = m.resolve(ns, base).ok()?.full.clone();
    }
    None
}

/// An area row's `X,Y size LxK` (D 8.11).
fn area_rect(row: &rlml_core::syntax::RawItem) -> Option<(i32, i32, i32, i32)> {
    let (x, y) = row.word(0)?.split_once(',')?;
    let i = row.tokens.iter().position(|t| t.is("size"))?;
    let (w, h) = row.word(i + 1)?.split_once('x')?;
    Some((
        x.trim().parse().ok()?,
        y.trim().parse().ok()?,
        w.parse().ok()?,
        h.parse().ok()?,
    ))
}
