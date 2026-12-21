//! The model and the state together: instances from data (M 3.2), cards
//! and draws (D 6), loading maps (D 8) and the new game (M 5.1).
//!
//! `created` events and `begin` need the interpreter; until it runs them,
//! instances whose `created` is due wait in [`World::created`] in the
//! order M 3.2 gives (members before their holder).

use super::rng::Rng;
use super::state::{DeckState, MapState, Place, State};
use super::value::{Area, Card, ComponentValue, Dir, EntityId, MapId, Pos, Side, Value};
use crate::fields::{self, Values, component_fields, is_dice, is_int, is_range};
use crate::model::{Def, Kind, Model, glyph_char};
use crate::names;
use crate::rs::types::{self, Ty};
use crate::syntax::{Modifier, RawBlock, RawItem};
use crate::token::{Token, tokenize};

/// The holder of `game`'s collection fields (D 5.5): `game` is not an
/// instance.
pub const GAME: EntityId = usize::MAX;

/// The default cost of a command (M 6.1.3).
pub const DEFAULT_COST: i64 = 120;

pub type RtResult<T> = Result<T, String>;

/// A map block's drawing, legend rows by character and `at:` rows.
pub(crate) type MapParts = (Vec<String>, Vec<(char, RawItem)>, Vec<RawItem>);

#[derive(Clone)]
pub struct World<'m> {
    pub m: &'m Model,
    pub s: State,
    /// The game stream (M 4.1).
    pub rng: Rng,
    /// Instances whose `created` event is due, in order (M 3.2 step 7).
    pub created: Vec<EntityId>,
    /// Runtime warnings, such as a full collection (D 5.4).
    pub warnings: Vec<String>,
    /// Log messages written so far (D 11.4).
    pub log: Vec<LogEntry>,
    /// Sounds made since the last wake (M 6.8).
    pub sounds: Vec<Noise>,
    /// Travels waiting for the action's end (M 6.1.7).
    pub travels: Vec<Travel>,
    /// A `pace(t)` call's new pace, set at the action's end (M 6.1.2);
    /// 0 ends the pace.
    pub pace_at_end: Option<i64>,
    /// What the running scene waits for, set by `say` and `wait confirm`.
    pub pause: Option<Pause>,
    /// A scene is skipped: `say` goes to the log without a window, `wait
    /// confirm` passes and presentation is left out (RS 9.8).
    pub scene_skipping: bool,
    /// A timeline row's duration asks a state-changing call for a tween
    /// (RS 9.1); the call leaves its steps in `tween_out`.
    pub(crate) tweening: Option<i64>,
    pub(crate) tween_out: Option<super::timeline::Steps>,
    /// The timeline row now is `always`, and its duration (RS 9.8).
    pub(crate) row_always: bool,
    pub(crate) row_span: i64,
    /// `stop(track:)` calls of the row now.
    pub(crate) stop_tracks: Vec<String>,
    /// Presentation calls for the front end, oldest first (M 7): it takes
    /// them out. Not state.
    pub effects: Vec<Effect>,
    /// The front end plays sound: world sounds the players hear go to
    /// `effects` as `heard` (M 7.6). Off, nothing is worked out for them.
    pub hear_sounds: bool,
    /// `play` handles given so far (M 9.3): not state.
    pub sound_handles: u64,
    /// `checkpoint`, `rollback`, `delete_save` and `autosave` calls waiting
    /// for the action's end (M 6.1.7 steps 2–5).
    pub saves: SaveCalls,
    /// Nested calls and events now (M 6.2, `game.call_depth`).
    pub depth: u32,
    /// Development mode's breakpoints and stepping (M 5.7): asked before
    /// every statement. Not state.
    pub debug: Option<super::debug::Shared>,
    /// The active map's change at the microstep's end: from and to.
    pub switch: Option<(MapId, MapId)>,
    /// Sounds ever made; `sounds` holds the newest of them.
    pub sounds_made: u64,
    /// The generation running now (M 6.5). Not state.
    pub(crate) generating: Option<super::generate::Generating>,
    /// The local name a random kernel's call is assigned to, by the call's
    /// position: its key (M 6.5.1). Not state.
    pub(crate) gen_key: Option<(crate::rs::ast::Pos, String)>,
    /// Development tools (RLML-generointi.md step 6): parameters given
    /// instead of the map line's, a local to keep from the chosen attempt,
    /// and the last generation's figures. Not state.
    pub gen_set: Vec<(String, Value)>,
    pub gen_show: Option<String>,
    pub gen_shown: Option<Value>,
    /// Keep every local of the chosen attempt in `gen_locals` (Kartografi's
    /// scope, RLML-kartografi.md step 3b).
    pub gen_capture: bool,
    pub gen_locals: Vec<(String, Value)>,
    pub gen_last: Option<super::generate::GenStats>,
    /// Where each listener's wake interval starts in the sound count.
    pub heard_mark: std::collections::BTreeMap<EntityId, u64>,
    /// What each listener heard at its last wake, loudest first (M 6.8).
    pub heard: std::collections::BTreeMap<EntityId, Vec<super::value::Sound>>,
    /// The player's last view, for a dead player's `sees` (M 7.2).
    pub last_view: Option<(MapId, std::collections::BTreeSet<(i32, i32)>)>,
    /// The map area's written cells, read once (M 7.1).
    map_area: crate::model::MapArea,
    /// Tile looks by tile name, resolved once: the style rows do not change
    /// during a session, and drawing asks for every cell of every frame.
    pub(crate) looks: std::cell::RefCell<std::collections::HashMap<String, super::view::Look>>,
    /// The front end's `palette` colors over the style's, by the color's
    /// full name (RS 9.1, D 9.1): presentation, not saved.
    pub(crate) palette: std::collections::BTreeMap<String, super::view::Rgb>,
    /// The `palette` calls going on: a color's full name, the color it
    /// goes from and to, and the start and length in milliseconds.
    pub(crate) palette_tweens:
        std::collections::BTreeMap<String, (super::view::Rgb, super::view::Rgb, i64, i64)>,
    /// Tile flags (`lit`, `forget`) by tile name and flag, resolved once
    /// for the same reason (D 7.5).
    /// Tile flags (`lit`, `forget`) and the tiles' own `blocks` values,
    /// by flag or blocked thing and then tile: they follow from the model
    /// alone, so they are kept for good.
    pub(crate) flags: std::cell::RefCell<
        std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    >,
    pub(crate) tile_blocks: std::cell::RefCell<
        std::collections::HashMap<String, std::collections::HashMap<String, bool>>,
    >,
    /// Tiles' heights by tile name, resolved once (D 7.5).
    pub(crate) tile_heights: std::cell::RefCell<std::collections::HashMap<String, i64>>,
    /// The profile's fields written since the front end last took them
    /// (M 5.6), component and field.
    pub profile_touched: std::collections::BTreeSet<(String, String)>,
    /// The profile's snapshot at the session's start, for the input log
    /// (M 4.4).
    pub profile_start: Vec<ComponentValue>,
    /// The shared view held while the presentation evaluates queries,
    /// which cannot change the state: `in_view` reads it instead of
    /// casting the view again for each call (M 7.7).
    pub(crate) held_view: Option<(MapId, std::collections::BTreeSet<(i32, i32)>)>,
}

/// The save calls of an action, done at its end (M 6.1.7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveCalls {
    /// `checkpoint()` or `rollback()`: the last of them in the action
    /// decides (M 5.3).
    pub point: Option<Point>,
    /// `delete_save(checkpoint)`, or the checkpoint part of `all`.
    pub delete_checkpoint: bool,
    /// `delete_save(auto)`, or that part of `all`.
    pub delete_auto: bool,
    /// `autosave()`.
    pub autosave: bool,
    /// A member arrived on a map: the `on arrive` point (M 5.4).
    pub arrived: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point {
    Checkpoint,
    Rollback,
}

/// A `log` call: the message key and its text arguments. `speech` marks
/// a `say` line, which the log group `SPEECH` shows (M 7.4).
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub key: String,
    pub args: Vec<(String, Value)>,
    pub speech: bool,
}

/// A presentation call for the front end (M 7): `pan`, `shake`, `fade`,
/// `play`, `fly` or `reveal`, its arguments, and the timeline row's
/// duration in milliseconds (0 outside one).
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub call: String,
    pub args: Vec<(Option<String>, Value)>,
    pub span: i64,
}

/// What a foreground scene waits for (RS 9.5, M 7.4).
#[derive(Debug, Clone, PartialEq)]
pub enum Pause {
    /// `say`: a modal window until the player confirms.
    Say {
        key: String,
        args: Vec<(String, Value)>,
        speaker: Option<EntityId>,
    },
    /// `wait confirm`: a confirmation without a text.
    Confirm,
    /// `choice`: the items as the player sees them, and the options to go
    /// on with (RS 9.7). `scene` names the item keys `<scene>.<item>`.
    Choice {
        scene: String,
        items: Vec<ChoiceItem>,
        options: Vec<crate::rs::ast::ChoiceOption>,
    },
    /// `open MENU(…)`: the menu or panel, until it closes; `into` takes
    /// `x = open …`'s value.
    Open { name: String, into: Option<String> },
    /// `x = wait number(a..b)` or `x = wait text(N)` (RS 9.7).
    Ask { into: String, kind: AskKind },
}

/// A `choice` item as shown: its name (the text key's last part), the key's
/// parameters, and for an `adjust` item its value and range.
#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceItem {
    pub name: String,
    pub args: Vec<(String, Value)>,
    pub enabled: bool,
    pub adjust: Option<(i64, i64, i64)>,
}

/// What a field asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskKind {
    /// A number from `lo` to `hi`.
    Number { lo: i64, hi: i64 },
    /// A text of at most `max` characters.
    Text { max: usize },
}

/// A `noise` call (M 6.8).
#[derive(Debug, Clone, PartialEq)]
pub struct Noise {
    pub at: Pos,
    pub kind: String,
    pub source: Option<EntityId>,
    pub time: i64,
}

/// A `travel` call, done at the action's end (M 6.1.7, M 6.7).
#[derive(Debug, Clone, PartialEq)]
pub struct Travel {
    pub who: EntityId,
    pub map: String,
    pub at: String,
    pub align: bool,
    /// `align: NIMIÖ`: the start cell's index in this group (D 8.5)
    pub align_by: Option<String>,
    /// `to:`, a cell of the target map instead of a label (RS 6.4)
    pub to: Option<(i32, i32)>,
}

/// The order of two values for a sorted list: numbers, texts and names;
/// other values are equal, so they keep their order.
fn order(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.cmp(y),
        (Value::Text(x), Value::Text(y)) | (Value::Name(x), Value::Name(y)) => x.cmp(y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => std::cmp::Ordering::Equal,
    }
}

/// `viive = max(1, ceil(hinta × 10 / nopeus))`; no wake at speed 0 or less
/// (M 6.1.3).
pub fn delay(cost: i64, speed: i64) -> Option<i64> {
    (speed > 0).then(|| ((cost * 10 + speed - 1) / speed).max(1))
}

fn toks(text: &str) -> Vec<Token> {
    tokenize(text).unwrap_or_default()
}

impl<'m> World<'m> {
    pub fn new(m: &'m Model, seed: u64) -> World<'m> {
        let mut s = State::default();
        s.game.seed = seed;
        World {
            m,
            s,
            rng: Rng::from_seed(seed),
            created: vec![],
            warnings: vec![],
            log: vec![],
            sounds: vec![],
            travels: vec![],
            pace_at_end: None,
            pause: None,
            scene_skipping: false,
            tweening: None,
            tween_out: None,
            row_always: false,
            row_span: 0,
            stop_tracks: vec![],
            effects: vec![],
            hear_sounds: false,
            sound_handles: 0,
            saves: SaveCalls::default(),
            depth: 0,
            debug: None,
            switch: None,
            sounds_made: 0,
            generating: None,
            gen_key: None,
            gen_set: vec![],
            gen_show: None,
            gen_shown: None,
            gen_capture: false,
            gen_locals: vec![],
            gen_last: None,
            heard_mark: Default::default(),
            heard: Default::default(),
            last_view: None,
            map_area: m.map_area(),
            looks: Default::default(),
            palette: Default::default(),
            palette_tweens: Default::default(),
            flags: Default::default(),
            tile_blocks: Default::default(),
            tile_heights: Default::default(),
            profile_touched: Default::default(),
            profile_start: vec![],
            held_view: None,
        }
    }

    pub(crate) fn component_ns(&self, full: &str) -> Option<String> {
        self.m
            .defs
            .get(full)
            .and_then(|d| d.full.rsplit_once('.').map(|(n, _)| n.to_string()))
    }

    /// A field's type, from the component's definition or the engine's.
    pub(crate) fn field_ty(&self, component: &str, field: &str) -> Ty {
        if names::is_vocabulary(component) {
            return crate::rs::sigs::engine_component_field(component, field)
                .unwrap_or(Ty::Unknown);
        }
        let Some(def) = self.m.defs.get(component) else {
            return Ty::Unknown;
        };
        let ns = self.component_ns(component);
        component_fields(def)
            .into_iter()
            .find(|f| f.name == field)
            .map(|f| {
                types::parse(&f.ty, &|n| {
                    self.m
                        .resolve(ns.as_deref(), n)
                        .is_ok_and(|d| d.kind == Kind::Component)
                })
                .unwrap_or(Ty::Unknown)
            })
            .unwrap_or(Ty::Unknown)
    }

    fn field_defs(&self, component: &str) -> Vec<fields::Field> {
        if names::is_vocabulary(component) {
            return fields::engine_component(component).unwrap_or_default();
        }
        self.m
            .defs
            .get(component)
            .map(component_fields)
            .unwrap_or_default()
    }

    // ---- data values (D 5.1) ----

    /// A data value of type `ty` as written; dice and ranges in number
    /// fields stay unrolled until the instance is created (M 3.2 step 4).
    /// Is the player's own save stopped: a member is on a `nosave` map
    /// (D 8.1, M 5.2)? Automatic saves and checkpoints go on.
    pub fn save_blocked(&self) -> bool {
        // a scene, a dialogue or an `open` menu waits (M 5.2)
        if self.pause.is_some() {
            return true;
        }
        let members = self.s.players().into_iter().chain(self.s.player);
        members.filter_map(|e| self.s.at(e)).any(|p| {
            let name = &self.s.maps[p.map].name;
            self.m
                .defs
                .get(name)
                .and_then(|d| d.block())
                .is_some_and(|b| b.has_arg("nosave"))
        })
    }

    pub fn data_value(&self, ty: &Ty, text: &str, ns: Option<&str>) -> RtResult<Value> {
        let t = text.trim();
        if t == "none" {
            return Ok(Value::None);
        }
        let words = toks(t);
        let one = words.first().map(|w| w.text.as_str()).unwrap_or("");
        Ok(match ty {
            Ty::Number | Ty::Dice | Ty::Percent | Ty::Range => {
                number_value(one).ok_or_else(|| format!("`{t}` is not a number"))?
            }
            Ty::Bool => Value::Bool(one == "true"),
            Ty::Text => Value::Text(words.first().map(|w| w.text.clone()).unwrap_or_default()),
            Ty::Dir => {
                Value::Dir(Dir::parse(one).ok_or_else(|| format!("`{one}` is not a direction"))?)
            }
            Ty::Side => Value::Side(
                Side::parse(one).ok_or_else(|| format!("`{one}` is not a relative direction"))?,
            ),
            Ty::Label => Value::Name(one.to_string()),
            Ty::Name => Value::Name(self.full_name(one, ns)),
            Ty::Deck => Value::Deck(self.full_name(one, ns)),
            Ty::Table => Value::Table(self.full_name(one, ns)),
            Ty::Card => Value::Card(self.card(&words, ns)?),
            Ty::Area => Value::Area(Area::default()),
            Ty::List(m) => Value::List(
                words
                    .iter()
                    .map(|w| self.data_value(m, &w.text, ns))
                    .collect::<RtResult<_>>()?,
            ),
            Ty::Dict(k, v) => {
                let mut pairs = Vec::new();
                for pair in words.chunks(2) {
                    if let [a, b] = pair {
                        pairs.push((
                            self.data_value(k, &a.text, ns)?,
                            self.data_value(v, &b.text, ns)?,
                        ));
                    }
                }
                Value::Dict(pairs)
            }
            _ => Value::None,
        })
    }

    /// The full name of a written name: a definition, or a tile with its
    /// variant and index (`STAIR.down` → `STAIR.down` of `STAIR`'s full
    /// name).
    pub fn full_name(&self, written: &str, ns: Option<&str>) -> String {
        self.m.full_name(written, ns)
    }

    /// The zero of a type: 0, `false`, `0,0`, `none`, empty (D 5.1).
    /// The profile as the data has it, with `file`'s values for the
    /// components and fields both have. A component or field the data
    /// added gets its start value; one the data dropped stays out of the
    /// view (D 3.5).
    fn profile_view(&mut self, file: &[ComponentValue]) -> RtResult<Vec<ComponentValue>> {
        let mut out: Vec<ComponentValue> = Vec::new();
        let m = self.m;
        for b in &m.profiles {
            for item in b.items.iter().filter(|i| !names::is_vocabulary(i.key())) {
                let ns = item.namespace.as_deref();
                let row = Values { m, ns }.row(item)?;
                let mut cv =
                    self.given_fields(&row.component, &row.values[..row.given], ns, item)?;
                for f in self.field_defs(&row.component) {
                    if cv.get(&f.name).is_none() {
                        let ty = self.field_ty(&row.component, &f.name);
                        let v = match &f.default {
                            Some(d) => self.data_value(&ty, d, ns)?,
                            None => Self::zero(&ty),
                        };
                        cv.set(&f.name, v);
                    }
                }
                if let Some(saved) = file.iter().find(|c| c.name == cv.name) {
                    for (f, v) in cv.fields.iter_mut() {
                        if let Some(sv) = saved.get(f) {
                            *v = sv.clone();
                        }
                    }
                }
                match out.iter_mut().find(|c| c.name == cv.name) {
                    Some(old) => *old = cv,
                    None => out.push(cv),
                }
            }
        }
        Ok(out)
    }

    /// A list field as its type keeps it (D 5.1): `list T N sort F desc`
    /// keeps the list in order of F, largest first with `desc`, and at most
    /// N long, dropping the last in order or, without `sort`, the oldest.
    pub fn keep_list(&self, component: &str, field: &str, v: Value) -> Value {
        let Value::List(mut items) = v else { return v };
        let Some(f) = self
            .field_defs(component)
            .into_iter()
            .find(|f| f.name == field)
        else {
            return Value::List(items);
        };
        let words: Vec<&str> = f.ty.split_whitespace().collect();
        if words.first() != Some(&"list") {
            return Value::List(items);
        }
        let max = words
            .iter()
            .skip(2)
            .take_while(|w| **w != "sort")
            .find_map(|w| w.parse::<usize>().ok());
        let sort = words.iter().position(|w| *w == "sort");
        if let Some(i) = sort {
            let by = words
                .get(i + 1)
                .filter(|w| **w != "desc")
                .map(|w| w.to_string());
            let desc = words[i..].contains(&"desc");
            let key = |v: &Value| match (&by, v) {
                (Some(k), Value::Component(c)) => c.get(k).cloned().unwrap_or(Value::None),
                _ => v.clone(),
            };
            items.sort_by(|a, b| {
                let o = order(&key(a), &key(b));
                if desc { o.reverse() } else { o }
            });
        }
        if let Some(n) = max
            && items.len() > n
        {
            if sort.is_some() {
                items.truncate(n);
            } else {
                items.drain(..items.len() - n);
            }
        }
        Value::List(items)
    }

    fn zero(ty: &Ty) -> Value {
        match ty {
            Ty::Number | Ty::Dice | Ty::Percent => Value::Number(0),
            Ty::Bool => Value::Bool(false),
            Ty::Text => Value::Text(String::new()),
            Ty::List(_) => Value::List(vec![]),
            Ty::Dict(..) => Value::Dict(vec![]),
            Ty::Area => Value::Area(Area::default()),
            Ty::Collection(_) => Value::Collection(vec![]),
            _ => Value::None,
        }
    }

    // ---- cards and draws (D 6) ----

    /// A data card: `TARGET [count] [COMPONENT values …]` (D 6.4).
    pub fn card(&self, words: &[Token], ns: Option<&str>) -> RtResult<Card> {
        let Some(first) = words.first() else {
            return Ok(Card {
                entity: None,
                count: None,
                overrides: vec![],
            });
        };
        if first.text == "none" {
            return Ok(Card {
                entity: None,
                count: None,
                overrides: vec![],
            });
        }
        let target = self.full_name(&first.text, ns);
        let mut rest = &words[1..];
        let mut count = None;
        if let Some(n) = rest.first()
            && (n.text == "all" || number_value(&n.text).is_some())
        {
            count = Some(Box::new(if n.text == "all" {
                Value::All
            } else {
                number_value(&n.text).unwrap()
            }));
            rest = &rest[1..];
        }
        if rest.first().is_some_and(|t| t.text == "copy") {
            rest = &rest[1..];
        }
        let v = Values { m: self.m, ns };
        let is_comp = |w: &str| {
            if names::is_vocabulary(w) {
                fields::engine_component(w).is_some()
            } else {
                self.m
                    .resolve(ns, w)
                    .is_ok_and(|d| d.kind == Kind::Component)
            }
        };
        let starts: Vec<usize> = (0..rest.len())
            .filter(|&i| is_comp(&rest[i].text))
            .collect();
        let mut overrides = Vec::new();
        for (k, &s) in starts.iter().enumerate() {
            let e = starts.get(k + 1).copied().unwrap_or(rest.len());
            let text = crate::fields::join(&rest[s..e]);
            let item = RawItem::new("", 0, ns.map(String::from), &text).map_err(|d| d.message)?;
            let row = v.row(&item)?;
            let cv = self.given_fields(&row.component, &row.values[..row.given], ns, &item)?;
            overrides.push((row.component.clone(), Value::Component(cv)));
        }
        Ok(Card {
            entity: Some(target),
            count,
            overrides,
        })
    }

    /// A component value with only the fields given on a row.
    /// An entity kind's components with the fields its rows write, down
    /// the inheritance chain, as `spawn` reads them before it rolls or
    /// fills in defaults: what `update existing` compares (M 5.7).
    pub(crate) fn written_fields(&self, full: &str) -> RtResult<Vec<ComponentValue>> {
        let mut out = Vec::new();
        for (comp, item) in self.entity_rows(full)? {
            let ns = item.namespace.as_deref();
            let row = Values { m: self.m, ns }
                .row(&item)
                .map_err(|e| format!("{}:{}: {e}", item.file, item.line))?;
            out.push(self.given_fields(&comp, &row.values[..row.given], ns, &item)?);
        }
        Ok(out)
    }

    fn given_fields(
        &self,
        component: &str,
        given: &[(String, String)],
        ns: Option<&str>,
        item: &RawItem,
    ) -> RtResult<ComponentValue> {
        let mut cv = ComponentValue {
            name: component.to_string(),
            fields: vec![],
        };
        if component == "blocks" {
            let values = item.tokens[1..]
                .iter()
                .map(|t| Value::Name(t.text.clone()))
                .collect();
            cv.fields.push(("values".into(), Value::List(values)));
            return Ok(cv);
        }
        for (f, text) in given {
            let ty = self.field_ty(component, f);
            // a collection's initial content is a draw, kept as written
            let v = if matches!(ty, Ty::Collection(_)) {
                Value::Text(text.clone())
            } else {
                self.data_value(&ty, text, ns)?
            };
            cv.fields.push((f.clone(), v));
        }
        Ok(cv)
    }

    /// Draws `n` cards from a shared deck: the draw pile from the top, a
    /// `shuffled` deck reshuffling its discards when the pile runs out
    /// (D 6.2).
    pub fn draw_deck(&mut self, deck: &str, n: Option<usize>) -> RtResult<Vec<Card>> {
        let shuffled = self
            .m
            .defs
            .get(deck)
            .and_then(Def::block)
            .is_some_and(|b| b.has_arg("shuffled"));
        let mut out = Vec::new();
        let all = n.is_none();
        let want = n.unwrap_or(usize::MAX);
        while out.len() < want {
            let state = self
                .s
                .deck_mut(deck)
                .ok_or_else(|| format!("no deck `{deck}`"))?;
            if state.draw.is_empty() {
                if all || !shuffled || state.discard.is_empty() {
                    break;
                }
                let mut pile = std::mem::take(&mut state.discard);
                self.rng.shuffle(&mut pile);
                self.s.deck_mut(deck).unwrap().draw = pile;
                continue;
            }
            let state = self.s.deck_mut(deck).unwrap();
            let card = state.draw.remove(0);
            state.discard.push(card.clone());
            out.push(card);
        }
        Ok(out)
    }

    /// Rolls a table and gives the row's cards (D 6.5).
    pub fn draw_table(&mut self, table: &str) -> RtResult<Vec<Card>> {
        let def = self
            .m
            .defs
            .get(table)
            .ok_or_else(|| format!("no table `{table}`"))?;
        let b = def
            .block()
            .ok_or_else(|| format!("`{table}` is not a data table"))?
            .clone();
        let ns = b.namespace.clone();
        let dice = b.args.first().map(|t| t.text.clone()).unwrap_or_default();
        let roll = match number_value(&dice) {
            Some(Value::Dice { n, sides, bonus }) => self.rng.dice(n, sides, bonus),
            Some(Value::Number(k)) => k,
            _ => return Err(format!("table `{table}` has no dice")),
        };
        for item in &b.items {
            let hit = match number_value(item.key()) {
                Some(Value::Number(k)) => k == roll,
                Some(Value::Range(a, b)) => roll >= a && b.is_none_or(|b| roll <= b),
                _ => false,
            };
            if hit {
                return Ok(vec![self.card(&item.tokens[1..], ns.as_deref())?]);
            }
        }
        Ok(vec![])
    }

    /// Spawns a card: its count of separate instances, a nested deck or
    /// table drawn (D 6.2, M 3.2). `place` gives each instance its place.
    pub fn spawn_card(
        &mut self,
        card: &Card,
        place: &dyn Fn(&State) -> Place,
    ) -> RtResult<Vec<EntityId>> {
        let Some(target) = &card.entity else {
            return Ok(vec![]);
        };
        let count = match card.count.as_deref() {
            None => 1,
            Some(Value::All) => usize::MAX,
            Some(v) => self.roll(v).max(0) as usize,
        };
        match self.m.kind(target) {
            Some(Kind::Deck) => {
                let cards = self.draw_deck(target, (count != usize::MAX).then_some(count))?;
                let mut out = Vec::new();
                for c in cards {
                    out.extend(self.spawn_card(&c, place)?);
                }
                Ok(out)
            }
            Some(Kind::Table) => {
                let mut out = Vec::new();
                for _ in 0..count.min(1000) {
                    for c in self.draw_table(target)? {
                        out.extend(self.spawn_card(&c, place)?);
                    }
                }
                Ok(out)
            }
            Some(Kind::Entity) => {
                let mut out = Vec::new();
                for _ in 0..count.min(1000) {
                    let p = place(&self.s);
                    out.push(self.spawn(target, &card.overrides, p)?);
                }
                Ok(out)
            }
            _ => Err(format!("`{target}` is not an entity, deck or table")),
        }
    }

    /// Rolls dice and ranges; numbers stay (M 3.2 step 4).
    pub fn roll(&mut self, v: &Value) -> i64 {
        match v {
            Value::Number(n) => *n,
            Value::Dice { n, sides, bonus } => self.rng.dice(*n, *sides, *bonus),
            Value::Range(a, Some(b)) => self.rng.range(*a, *b).unwrap_or(*a),
            Value::Percent(p) => *p,
            _ => 0,
        }
    }

    // ---- instances (M 3.2) ----

    /// The component rows of an entity through its `extends` chain: the
    /// child's row replaces the parent's for the same component, and
    /// `drop` removes it (D 5.2).
    fn entity_rows(&self, full: &str) -> RtResult<Vec<(String, RawItem)>> {
        let def = self
            .m
            .defs
            .get(full)
            .ok_or_else(|| format!("no entity `{full}`"))?;
        let b = def
            .block()
            .ok_or_else(|| format!("`{full}` is not a data entity"))?;
        let mut rows = match b.arg_after("extends") {
            Some(parent) => {
                let p = self
                    .m
                    .resolve_kind(b.namespace.as_deref(), parent, &[Kind::Entity])?;
                if p.full == full {
                    return Err(format!("`{full}` extends itself"));
                }
                self.entity_rows(&p.full.clone())?
            }
            None => vec![],
        };
        let v = Values {
            m: self.m,
            ns: b.namespace.as_deref(),
        };
        for item in &b.items {
            let (marker, row) = item.marker();
            let comp = if names::is_vocabulary(row.key()) {
                row.key().to_string()
            } else {
                v.row(&row)
                    .map(|r| r.component)
                    .unwrap_or_else(|_| row.key().to_string())
            };
            match marker {
                Modifier::Drop => rows.retain(|(c, _)| c != &comp),
                _ => match rows.iter_mut().find(|(c, _)| c == &comp) {
                    Some(slot) => slot.1 = row,
                    None => rows.push((comp, row)),
                },
            }
        }
        Ok(rows)
    }

    /// Creates an instance of entity `full` with card overrides at `place`
    /// (M 3.2 steps 1–8; step 7, `created`, is queued).
    pub fn spawn(
        &mut self,
        full: &str,
        overrides: &[(String, Value)],
        place: Place,
    ) -> RtResult<EntityId> {
        // 1. components through the inheritance chain
        let rows = self.entity_rows(full)?;
        let mut comps = Vec::new();
        for (comp, item) in &rows {
            let ns = item.namespace.as_deref();
            let row = Values { m: self.m, ns }
                .row(item)
                .map_err(|e| format!("{}:{}: {e}", item.file, item.line))?;
            comps.push((
                comp.clone(),
                self.given_fields(comp, &row.values[..row.given], ns, item)?,
                item.namespace.clone(),
            ));
        }
        // 2. overrides
        for (comp, value) in overrides {
            let given = match value {
                Value::Component(cv) => cv.clone(),
                // a one-field component's value given directly (RS 2.8)
                v => {
                    let field = self
                        .field_defs(comp)
                        .first()
                        .map(|f| f.name.clone())
                        .unwrap_or_default();
                    ComponentValue {
                        name: comp.clone(),
                        fields: vec![(field, v.clone())],
                    }
                }
            };
            match comps.iter_mut().find(|(c, _, _)| c == comp) {
                Some((_, cv, _)) => {
                    for (f, v) in given.fields {
                        cv.set(&f, v);
                    }
                }
                None => comps.push((comp.clone(), given, self.component_ns(comp))),
            }
        }
        // 3.–4. defaults, zeros and rolls
        let mut done = Vec::new();
        let mut collections = Vec::new();
        for (comp, mut cv, ns) in comps {
            for f in self.field_defs(&comp) {
                let ty = self.field_ty(&comp, &f.name);
                if cv.get(&f.name).is_none() {
                    let v = match &f.default {
                        // `default now`: another field of the same component (D 5.1)
                        Some(d) if cv.get(d).is_some() => cv.get(d).cloned().unwrap(),
                        Some(d) if matches!(ty, Ty::Collection(_)) => Value::Text(d.clone()),
                        Some(d) => self.data_value(&ty, d, ns.as_deref())?,
                        None => Self::zero(&ty),
                    };
                    cv.set(&f.name, v);
                }
                if ty == Ty::Number
                    && let Some(v) = cv.get(&f.name).cloned()
                    && matches!(v, Value::Dice { .. } | Value::Range(..))
                {
                    let n = self.roll(&v);
                    cv.set(&f.name, Value::Number(n));
                }
                if matches!(ty, Ty::Collection(_))
                    && let Some(Value::Text(draw)) = cv.get(&f.name).cloned()
                {
                    collections.push((comp.clone(), f.name.clone(), draw, ns.clone()));
                    cv.set(&f.name, Value::Collection(vec![]));
                }
            }
            done.push(cv);
        }
        let e = self.s.create(full);
        self.s.get_mut(e).components = done;
        // 5. collections: members are created first, so their `created` comes first
        for (comp, field, draw, ns) in collections {
            self.fill(e, &comp, &field, &draw, ns.as_deref())?;
        }
        // 6. the place
        self.s.get_mut(e).place = place.clone();
        // 7. `created`
        self.created.push(e);
        // a data member `- seat N` joins its seat if that seat is joined (D 5.3)
        if let Some(v) = self.s.get(e).get("seat").and_then(|c| c.get("n")).cloned() {
            // a seat that is not joined leaves no stray component
            self.s.get_mut(e).remove("seat");
            self.s.set_seat(e, crate::rt::state::State::seat_number(&v));
        }
        // 8. the wake queue for an actor on a map
        if let Place::Map(p) = place
            && self.s.is_actor(e)
        {
            self.wake_new(e, p.map);
        }
        Ok(e)
    }

    /// An actor that comes onto a map wakes after the default cost's delay
    /// (M 6.1.2).
    pub fn wake_new(&mut self, e: EntityId, map: MapId) {
        if let Some(d) = delay(DEFAULT_COST, self.speed(e)) {
            let now = self.s.maps[map].clock(self.s.game.time);
            self.s.schedule(e, now + d);
        }
    }

    /// `movement.speed`, 10 without it (M 6.1.3).
    pub fn speed(&self, e: EntityId) -> i64 {
        self.s
            .get(e)
            .get("movement")
            .and_then(|m| m.get("speed"))
            .and_then(Value::as_number)
            .unwrap_or(10)
    }

    /// Fills a collection field with its initial content: a draw from a
    /// deck or table, or an entity card (D 5.4).
    fn fill(
        &mut self,
        holder: EntityId,
        comp: &str,
        field: &str,
        draw: &str,
        ns: Option<&str>,
    ) -> RtResult<()> {
        let words = toks(draw);
        if words.is_empty() {
            return Ok(());
        }
        let card = self.card(&words, ns)?;
        let (c, f) = (comp.to_string(), field.to_string());
        let size = self
            .field_defs(comp)
            .into_iter()
            .find(|fd| fd.name == field)
            .and_then(|fd| {
                fd.ty
                    .split_whitespace()
                    .nth(1)
                    .and_then(|n| n.parse::<usize>().ok())
            });
        let members = self.spawn_card(&card, &|s: &State| Place::In {
            holder,
            component: c.clone(),
            field: f.clone(),
            slot: s.free_slot(holder, &c, &f),
        })?;
        if let Some(n) = size {
            for extra in members.iter().skip(n) {
                self.s.get_mut(*extra).alive = false;
                self.s.get_mut(*extra).place = Place::Nowhere;
                self.created.retain(|x| x != extra);
                self.warnings.push(format!(
                    "collection `{comp}.{field}` is full ({n} slots); a member was left out (D 5.4)"
                ));
            }
        }
        Ok(())
    }

    // ---- maps (D 8) ----

    /// Loads a drawn map once; a loaded map is kept (D 8.1).
    pub fn load_map(&mut self, full: &str) -> RtResult<MapId> {
        // a discarded `transient` map loads again in its own place (M 6.7)
        let slot = match self.s.map_id(full) {
            Some(id) if !self.s.maps[id].discarded => return Ok(id),
            slot => slot,
        };
        let def = self
            .m
            .defs
            .get(full)
            .ok_or_else(|| format!("no map `{full}`"))?;
        let Some(b) = def.block().cloned() else {
            return self.generate_map(full, slot);
        };
        self.load_drawn(full, &b, slot)
    }

    /// Loads the drawn map block `b` as the map `full` in `slot`, or in a
    /// new place: also a generator's `else MAP` (RS 8.5).
    pub(crate) fn load_drawn(
        &mut self,
        full: &str,
        b: &RawBlock,
        slot: Option<MapId>,
    ) -> RtResult<MapId> {
        let (drawing, mut legend, at_rows) = self.map_parts(b)?;
        if let Some(base) = b.arg_after("extends") {
            let base = self
                .m
                .resolve_kind(b.namespace.as_deref(), base, &[Kind::Map])?;
            let (_, base_legend, _) = self.map_parts(base.block().unwrap())?;
            let own: Vec<char> = legend.iter().map(|(c, _)| *c).collect();
            legend = base_legend
                .into_iter()
                .filter(|(c, _)| !own.contains(c))
                .chain(legend)
                .collect();
        }
        let size = b
            .arg_after("size")
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<i32>().ok()?, h.parse::<i32>().ok()?)));
        let (w, h) = size.unwrap_or((
            drawing.iter().map(|r| r.chars().count()).max().unwrap_or(0) as i32,
            drawing.len() as i32,
        ));
        let layers = self.layers();
        let default_layer = self.default_layer();
        let mut map = MapState::new(
            full,
            w,
            h,
            layers.iter().map(|(n, _, _)| n.clone()).collect(),
            self.s.game.time,
        );
        map.transient = b.has_arg("transient");
        // layer fills (D 7.2)
        for (i, (_, _, fill)) in layers.iter().enumerate() {
            if let Some(t) = fill {
                for y in 0..h {
                    for x in 0..w {
                        map.set_tile(i, x, y, Some(t.clone()));
                    }
                }
            }
        }
        for item in b.sub("vars") {
            let ty = literal_ty(item.rest(1));
            map.vars.push((
                item.key().to_string(),
                self.data_value(&ty, item.rest(1), item.namespace.as_deref())?,
            ));
        }
        let id = match slot {
            Some(id) => {
                self.s.maps[id] = map;
                id
            }
            None => {
                self.s.maps.push(map);
                self.s.maps.len() - 1
            }
        };
        // cells in reading order: tiles, labels, wires and `with` entities (M 4.2)
        let mut spawns: Vec<(Pos, RawItem)> = Vec::new();
        for (y, row) in drawing.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                if let Some((_, rest)) = legend.iter().find(|(lc, _)| *lc == c) {
                    let p = Pos {
                        map: id,
                        x: x as i32,
                        y: y as i32,
                    };
                    self.place_row(p, rest, default_layer, &mut spawns)?;
                }
            }
        }
        for item in &at_rows {
            let (x, y) = item
                .key()
                .split_once(',')
                .and_then(|(x, y)| Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?)))
                .ok_or("bad `at:` row")?;
            self.place_row(
                Pos { map: id, x, y },
                &item.shift(1),
                default_layer,
                &mut spawns,
            )?;
        }
        // the drawing is placed: the game's changes are kept from here on
        self.s.maps[id].tracking = true;
        spawns.sort_by_key(|(p, _)| (p.y, p.x));
        for (p, with) in spawns {
            let card = self.card(&with.tokens, with.namespace.as_deref())?;
            self.spawn_card(&card, &|_| Place::Map(p))?;
        }
        Ok(id)
    }

    /// Drawing, legend by character and `at:` rows of a map block.
    pub(crate) fn map_parts(&self, b: &RawBlock) -> RtResult<MapParts> {
        let mut legend = Vec::new();
        for item in b.sub("legend") {
            let (c, rest) = glyph_char(item)?;
            legend.retain(|(x, _): &(char, RawItem)| *x != c);
            legend.push((c, rest));
        }
        if !legend.iter().any(|(c, _)| *c == ' ') {
            legend.push((
                ' ',
                RawItem::new(&b.file, b.line, b.namespace.clone(), "none")
                    .map_err(|d| d.message)?,
            ));
        }
        Ok((b.drawing.clone(), legend, b.sub("at").cloned().collect()))
    }

    /// Terrain layers in order: name, `default` and `fill` (D 7.2); one
    /// unnamed layer without a `terrain` section.
    pub(crate) fn layers(&self) -> Vec<(String, bool, Option<String>)> {
        let rows: Vec<&RawItem> = self.m.section_rows("terrain").map(|(_, i)| i).collect();
        if rows.is_empty() {
            return vec![(String::new(), true, None)];
        }
        rows.iter()
            .map(|i| {
                let ns = i.namespace.as_deref();
                let fill = i
                    .tokens
                    .iter()
                    .position(|t| t.is("fill"))
                    .and_then(|k| i.word(k + 1))
                    .map(|t| self.full_name(t, ns));
                (
                    names::qualify(ns, i.key()),
                    i.tokens.iter().any(|t| t.is("default")),
                    fill,
                )
            })
            .collect()
    }

    pub(crate) fn default_layer(&self) -> usize {
        self.layers().iter().position(|(_, d, _)| *d).unwrap_or(0)
    }

    /// Applies a legend or `at:` row to a cell: tiles by layer, label, wire,
    /// and `with` entities to spawn after the tiles (D 8.2, D 8.9).
    pub(crate) fn place_row(
        &mut self,
        p: Pos,
        rest: &RawItem,
        default_layer: usize,
        spawns: &mut Vec<(Pos, RawItem)>,
    ) -> RtResult<()> {
        let ns = rest.namespace.clone();
        let words: Vec<&str> = rest.tokens.iter().map(|t| t.text.as_str()).collect();
        let kw = |w: &str| ["with", "as", "wire", "height"].contains(&w);
        let tile_end = words.iter().position(|w| kw(w)).unwrap_or(words.len());
        let tiles = &words[..tile_end];
        let layer_names: Vec<String> = self.s.maps[p.map].layers.clone();
        let mut i = 0;
        if tiles.len() % 2 == 1 {
            let t = (tiles[0] != "none").then(|| self.full_name(tiles[0], ns.as_deref()));
            self.s.maps[p.map].set_tile(default_layer, p.x, p.y, t);
            i = 1;
        }
        while i + 1 < tiles.len() {
            let layer = self.full_name(tiles[i], ns.as_deref());
            if let Some(l) = layer_names.iter().position(|n| *n == layer) {
                let t =
                    (tiles[i + 1] != "none").then(|| self.full_name(tiles[i + 1], ns.as_deref()));
                self.s.maps[p.map].set_tile(l, p.x, p.y, t);
            }
            i += 2;
        }
        let mut k = tile_end;
        while k < words.len() {
            let end = (k + 1..words.len())
                .find(|&j| kw(words[j]))
                .unwrap_or(words.len());
            match words[k] {
                "with" => spawns.push((p, rest.shift(k + 1).clone_until(end - k - 1))),
                "as" => {
                    let label = words[k + 1..end].last().copied().unwrap_or("");
                    self.s.maps[p.map].add_label(label, p.x, p.y);
                }
                "height" => {
                    if let Some(n) = words.get(k + 1).and_then(|w| w.parse::<i64>().ok()) {
                        self.s.maps[p.map].set_height(p.x, p.y, Some(n));
                    }
                }
                "wire" => {
                    let wire = words[k + 1..end].last().copied().unwrap_or("").to_string();
                    self.s.maps[p.map].wires.push(((p.x, p.y), wire));
                }
                _ => {}
            }
            k = end;
        }
        Ok(())
    }

    // ---- the new game (M 5.1) ----

    /// Computes a new game up to `begin` (M 5.1 steps 1–7). `seed` is used
    /// when the `game` block has none.
    pub fn new_game(m: &'m Model, seed: u64) -> RtResult<World<'m>> {
        Self::new_game_seats(m, seed, None)
    }

    /// `new_game` with `seats` joined seats from the join screen (M 8.2);
    /// `None` joins the game's lower bound. The count is clamped to the
    /// game's `seats a..b`.
    pub fn new_game_seats(m: &'m Model, seed: u64, seats: Option<u8>) -> RtResult<World<'m>> {
        Self::new_game_with(m, seed, seats, None)
    }

    /// `new_game_seats` with the profile file's components (M 5.1 step 2);
    /// `None` is the `profile` blocks' start values.
    pub fn new_game_with(
        m: &'m Model,
        seed: u64,
        seats: Option<u8>,
        profile: Option<&[ComponentValue]>,
    ) -> RtResult<World<'m>> {
        let mut w = Self::new_record(m, seed, seats, profile)?;
        let g = m.named_game().ok_or("no named `game` block")?.clone();
        let field = |name: &str| {
            g.items
                .iter()
                .find(|i| i.key() == name)
                .map(|i| i.rest(1).to_string())
        };
        // the game's start pace (M 6.1.2): `- pace 100ms`
        w.s.game.pace = field("pace").as_deref().and_then(time_ms).unwrap_or(0);
        // 5. the start map
        let ns = g.namespace.as_deref();
        let start = field("start").ok_or("the game has no `start`")?;
        let start_def = m.resolve(ns, &start)?;
        let start_map = match start_def.kind {
            Kind::Map => start_def.full.clone(),
            Kind::Deck | Kind::Table => {
                let card = w.card(&toks(&start), ns)?;
                let cards = match start_def.kind {
                    Kind::Deck => w.draw_deck(&start_def.full, Some(1))?,
                    _ => w.draw_table(&card.entity.clone().unwrap_or_default())?,
                };
                cards
                    .first()
                    .and_then(|c| c.entity.clone())
                    .ok_or("the start draw gave no map")?
            }
            k => return Err(format!("`start` is a {k}")),
        };
        w.s.game.start = Some(start_map.clone());
        // 6. load it
        let map = w.load_map(&start_map)?;
        // 7. the start search
        let at = field("at").unwrap_or_else(|| "START".into());
        w.s.game.at = w.search(map, &at, ns)?;
        if w.s.game.at.is_empty() {
            return Err(format!(
                "the start search `at {at}` finds no cell on map `{start_map}` (D 3.3)"
            ));
        }
        Ok(w)
    }

    /// A new game's steps 1–4 (M 5.1): the seed, seats, limits, profile,
    /// decks and the `game` block's components, without the start map.
    /// `rlml gen` makes a generated map alone on it.
    pub fn new_record(
        m: &'m Model,
        seed: u64,
        seats: Option<u8>,
        profile: Option<&[ComponentValue]>,
    ) -> RtResult<World<'m>> {
        let g = m.named_game().ok_or("no named `game` block")?.clone();
        let field = |name: &str| {
            g.items
                .iter()
                .find(|i| i.key() == name)
                .map(|i| i.rest(1).to_string())
        };
        // 1. the seed
        let seed = field("seed")
            .and_then(|s| s.parse::<i64>().ok())
            .map(|s| s as u64)
            .unwrap_or(seed);
        let mut w = World::new(m, seed);
        let (lo, hi) = field("seats")
            .as_deref()
            .and_then(seat_range)
            .unwrap_or((1, 1));
        // the checker keeps 1 <= lo <= hi <= 8 (D 3.3); a model that skipped
        // it gets its bounds in order, starting from seat 1 at least
        let (lo, hi) = (lo.min(hi).max(1), lo.max(hi).max(1));
        for n in 1..=seats.unwrap_or(lo).clamp(lo, hi) {
            w.s.join_seat(n);
        }
        w.s.party_each = field("party").as_deref() == Some("each");
        w.s.leash = field("leash").map_or(hi > 1, |l| l == "on");
        w.s.seat_range = (lo, hi);
        w.s.game.call_depth = field("call_depth")
            .and_then(|s| s.parse().ok())
            .unwrap_or(256);
        w.s.game.loop_steps = field("loop_steps")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1_000_000);
        // 2. the profile's snapshot: the data's components, with the file's
        // values for the fields both have (D 3.5)
        w.s.profile = w.profile_view(profile.unwrap_or_default())?;
        w.profile_start = w.s.profile.clone();
        // 3. decks: written order, `shuffled` ones shuffled by full name
        let decks: Vec<(String, RawBlock)> = m
            .defs
            .values()
            .filter(|d| d.kind == Kind::Deck)
            .filter_map(|d| d.block().map(|b| (d.full.clone(), b.clone())))
            .collect();
        for (name, b) in decks {
            let cards = b
                .items
                .iter()
                .map(|i| w.card(&i.tokens, b.namespace.as_deref()))
                .collect::<RtResult<Vec<_>>>()?;
            let mut state = DeckState {
                draw: cards,
                discard: vec![],
            };
            if b.has_arg("shuffled") {
                w.rng.shuffle(&mut state.draw);
            }
            w.s.decks.push((name, state));
        }
        // 4. the `game` block's components and collections
        let games: Vec<RawBlock> = m.games.clone();
        for gb in &games {
            for item in gb.items.iter().filter(|i| !names::is_vocabulary(i.key())) {
                let ns = item.namespace.as_deref();
                let row = Values { m, ns }.row(item)?;
                let mut cv = w.given_fields(&row.component, &row.values[..row.given], ns, item)?;
                for f in w.field_defs(&row.component) {
                    if cv.get(&f.name).is_none() {
                        let ty = w.field_ty(&row.component, &f.name);
                        let v = match &f.default {
                            Some(d) => w.data_value(&ty, d, ns)?,
                            None => Self::zero(&ty),
                        };
                        cv.set(&f.name, v);
                    }
                }
                let collections: Vec<(String, String)> = cv
                    .fields
                    .iter()
                    .filter_map(|(f, v)| {
                        if let Value::Text(t) = v
                            && matches!(w.field_ty(&row.component, f), Ty::Collection(_))
                        {
                            Some((f.clone(), t.clone()))
                        } else {
                            None
                        }
                    })
                    .collect();
                for (f, _) in &collections {
                    cv.set(f, Value::Collection(vec![]));
                }
                match w.s.game.components.iter_mut().find(|c| c.name == cv.name) {
                    Some(old) => *old = cv,
                    None => w.s.game.components.push(cv),
                }
                for (f, draw) in collections {
                    w.fill(GAME, &row.component, &f, &draw, ns)?;
                }
            }
        }
        Ok(w)
    }

    /// A data search on a map: a position, a label or a tile (D 8.8).
    pub fn search(&self, map: MapId, target: &str, ns: Option<&str>) -> RtResult<Area> {
        let words = toks(target);
        let first = words.first().map(|t| t.text.as_str()).unwrap_or("");
        if words.len() > 1 {
            return Err(format!(
                "`at {target}`: `near` and `from` searches are not supported yet"
            ));
        }
        let m = &self.s.maps[map];
        if let Some((x, y)) = first
            .split_once(',')
            .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
        {
            return Ok(Area::one(Pos { map, x, y }));
        }
        let label = m.label(first);
        if !label.is_empty() {
            return Ok(Area::new(
                label
                    .iter()
                    .map(|(x, y)| Pos { map, x: *x, y: *y })
                    .collect(),
            ));
        }
        let tile = self.full_name(first, ns);
        let mut cells = Vec::new();
        for y in 0..m.height {
            for x in 0..m.width {
                if (0..m.layers.len()).any(|l| {
                    m.tile(l, x, y)
                        .is_some_and(|t| t == tile || t.starts_with(&format!("{tile}.")))
                }) {
                    cells.push(Pos { map, x, y });
                }
            }
        }
        Ok(Area::new(cells))
    }
}

impl World<'_> {
    /// The layout's map area, read once (D 11.1); the front end draws the
    /// map at its written size and border.
    pub fn map_area(&self) -> crate::model::MapArea {
        self.map_area
    }

    /// `view_width()` and `view_height()` (M 7.1): the map area's cells
    /// inside its border as the layout's legend writes them (`size.width
    /// N`, `size.height N`, `size WxH`). They come from data, not from the
    /// screen, so a game runs the same at any window size (M 4). An axis
    /// without a written cell count is the active map's own size.
    pub fn view_dims(&self) -> (i32, i32) {
        let map = self
            .s
            .area_map()
            .map(|m| (self.s.maps[m].width, self.s.maps[m].height))
            .unwrap_or((0, 0));
        let (w, h) = self.map_area.cells();
        (w.unwrap_or(map.0), h.unwrap_or(map.1))
    }

    /// `leashed(who, to)` (M 6.1.10): with `leash on`, a seat's
    /// controlled member's step to `to` is refused when it would widen
    /// the bounding box of the other members on its map past the map
    /// area less two cells, on an axis where the box with the step is
    /// wider than with `who` where it is. A spread group can so always
    /// close up.
    pub fn leashed(&self, who: EntityId, to: Pos) -> bool {
        if !self.s.leash {
            return false;
        }
        let Some(n) = self.s.seat_of(who) else {
            return false;
        };
        if self.s.active(n) != Some(who) {
            return false;
        }
        let Some(here) = self.s.at(who) else {
            return false;
        };
        let group: Vec<Pos> = self
            .s
            .players()
            .into_iter()
            .filter(|&e| e != who)
            .filter_map(|e| self.s.at(e))
            .filter(|p| p.map == here.map)
            .collect();
        let Some(first) = group.first() else {
            return false;
        };
        let (mut left, mut right, mut top, mut bottom) = (first.x, first.x, first.y, first.y);
        for p in &group {
            left = left.min(p.x);
            right = right.max(p.x);
            top = top.min(p.y);
            bottom = bottom.max(p.y);
        }
        let span = |lo: i32, hi: i32, v: i32| hi.max(v) - lo.min(v) + 1;
        let (vw, vh) = self.view_dims();
        let (wide, was_wide) = (span(left, right, to.x), span(left, right, here.x));
        let (high, was_high) = (span(top, bottom, to.y), span(top, bottom, here.y));
        (wide > vw - 2 && wide > was_wide) || (high > vh - 2 && high > was_high)
    }
}

/// `seats a..b` (D 3.3), or a single number for `a..a`.
pub fn seat_range(s: &str) -> Option<(u8, u8)> {
    let (a, b) = s.split_once("..").unwrap_or((s, s));
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// A number, dice or range value as written (`3`, `1d6+2`, `-1..3`, `50%`).
pub fn number_value(s: &str) -> Option<Value> {
    if is_int(s) {
        return s.parse().ok().map(Value::Number);
    }
    if let Some(p) = s.strip_suffix('%').filter(|p| is_int(p)) {
        return p.parse().ok().map(Value::Percent);
    }
    if is_range(s) {
        let (a, b) = s.split_once("..")?;
        return Some(Value::Range(
            a.parse().ok()?,
            if b.is_empty() {
                None
            } else {
                Some(b.parse().ok()?)
            },
        ));
    }
    if is_dice(s) {
        let (body, bonus) = match s.find(['+', '-']) {
            Some(i) if i > 0 => (&s[..i], s[i..].parse::<i64>().ok()?),
            _ => (s, 0),
        };
        let (n, sides) = body.split_once('d')?;
        return Some(Value::Dice {
            n: if n.is_empty() { 1 } else { n.parse().ok()? },
            sides: sides.parse().ok()?,
            bonus,
        });
    }
    None
}

pub(crate) fn literal_ty(v: &str) -> Ty {
    if number_value(v).is_some() {
        Ty::Number
    } else if v == "true" || v == "false" {
        Ty::Bool
    } else if v.starts_with('"') {
        Ty::Text
    } else {
        Ty::Name
    }
}

trait CloneUntil {
    fn clone_until(&self, n: usize) -> RawItem;
}

impl CloneUntil for RawItem {
    /// The item's first `n` words.
    fn clone_until(&self, n: usize) -> RawItem {
        let n = n.min(self.tokens.len());
        let text = self.span(0, n).to_string();
        RawItem::new(&self.file, self.line, self.namespace.clone(), &text)
            .unwrap_or_else(|_| self.clone())
    }
}

/// `500ms` or `2s` as milliseconds.
pub(crate) fn time_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Some(n) = s.strip_suffix("ms") {
        return n.parse().ok();
    }
    s.strip_suffix('s')
        .and_then(|n| n.parse::<i64>().ok())
        .map(|n| n * 1000)
}
