//! Load-time checks (M 2.5): everything that can be known without the
//! game's state. Each check reports where the problem was written.

use std::collections::{BTreeMap, BTreeSet};

use unicode_width::UnicodeWidthChar;

use crate::error::Report;
use crate::fields::{self, Values, component_fields, is_int, is_pos};
use crate::model::{Def, Kind, Model, glyph_char};
use crate::names::{self, Index};
use crate::rogue::DeclKind;
use crate::syntax::{RawBlock, RawItem};
use crate::token::Token;

/// Engine actions a key, menu item or `{^…}` may name (M 9.1).
pub const ENGINE_ACTIONS: &[&str] = &[
    "save",
    "quit",
    "pass",
    // the speech mode: the speakers, also the narrator, or none (D 12.11)
    "speech",
    "repeat",
    "help",
    "confirm",
    "back",
    "close",
    "resume",
    "skip",
    "restart",
    "rewind",
    "new_game",
    "load_game",
    "exit",
    "next",
    "prev",
    "toggle",
    "travel_to",
    "look",
    "cursor",
    "follow",
    "verbs",
    "focus",
    "join",
    "leave_seat",
    "read",
    "tab",
    "tab.next",
    "tab.prev",
    "page.up",
    "page.down",
    "first",
    "last",
    "hold",
    "stop",
];

/// Engine events (M 9.1, M 9.6).
pub const ENGINE_EVENTS: &[&str] = &[
    "begin", "turn", "wake", "created", "removed", "enter", "leave", "arrive", "depart", "hear",
    "join", "part",
];

const GAME_FIELDS: &[&str] = &[
    "start",
    "at",
    "seed",
    "call_depth",
    "loop_steps",
    "keys",
    "title",
    "layout",
    "naming",
    "neighbors",
    "walk",
    "walk_stop",
    "walk_avoid",
    "leader",
    "rest",
    "follow_distance",
    "follow_ai",
    "masking",
    "seats",
    "party",
    "leash",
    "pace",
    "music",
    "tension",
];

const SETTINGS: &[&str] = &[
    "language",
    "style",
    "round",
    "idle",
    "hurry",
    "pace",
    "latch",
    "external",
    "external_timeout",
    "mouse",
    // the player's sound (D 12.11)
    "volume",
    "volume_sfx",
    "volume_music",
    "volume_speech",
    "volume_ambience",
    "speech",
    "narrator",
    "targeting",
];

/// A drawn map or prefab after its legend has been read.
#[derive(Debug, Default)]
struct Drawn {
    width: usize,
    height: usize,
    labels: BTreeSet<String>,
}

pub fn check(m: &Model, main: &str, r: &mut Report) {
    let mut logic_tiles = crate::rs::check::check(m, r);
    let calls_pace = logic_tiles.remove(crate::rs::check::CALLS_PACE);
    let mut c = Checker {
        m,
        r,
        drawn: BTreeMap::new(),
        used_tiles: logic_tiles,
    };
    c.components();
    c.maps();
    c.entities();
    c.labels();
    c.game(main);
    c.settings(main);
    c.autosave();
    c.profiles();
    c.tiles_section();
    c.style();
    c.paper_sections();
    c.layouts();
    c.logs();
    c.texts();
    c.keys(calls_pace);
    c.menus();
    c.sound_refs();
    c.code();
    c.std_shadowing();
    c.unused_tiles();
}

struct Checker<'a> {
    m: &'a Model,
    r: &'a mut Report,
    drawn: BTreeMap<String, Drawn>,
    used_tiles: BTreeSet<String>,
}

fn defs_of(m: &Model, kind: Kind) -> impl Iterator<Item = &Def> {
    m.defs.values().filter(move |d| d.kind == kind)
}

impl Checker<'_> {
    fn values<'b>(&'b self, ns: Option<&'b str>) -> Values<'b> {
        Values { m: self.m, ns }
    }

    fn components(&mut self) {
        for def in defs_of(self.m, Kind::Component) {
            let Some(b) = def.block() else { continue };
            if names::is_vocabulary(&b.name) || fields::engine_component(&def.full).is_some() {
                self.r.push(b.err(format!(
                    "`{}` is an engine component; give your own component an upper-case name",
                    b.name
                )));
            }
            let fields = component_fields(def);
            for (item, f) in b.items.iter().zip(&fields) {
                if !names::is_vocabulary(&f.name) && !names::is_name(&f.name) {
                    self.r
                        .push(item.err(format!("bad field name `{}`", f.name)));
                }
                if let Err(e) = fields::check_type(&f.ty) {
                    self.r.push(item.err(e));
                    continue;
                }
                // the same type reading as RogueScript's (D 5.1 = RS 2.6)
                let ns = b.namespace.as_deref();
                if let Err(e) = crate::rs::types::parse(&f.ty, &|n| {
                    self.m
                        .resolve(ns, n)
                        .is_ok_and(|d| d.kind == Kind::Component)
                }) {
                    self.r.push(item.err(e));
                    continue;
                }
                if let Some(d) = &f.default {
                    // a default may name another field of the same component
                    if fields.iter().any(|o| &o.name == d) {
                        continue;
                    }
                    let toks = crate::token::tokenize(d).unwrap_or_default();
                    let v = self.values(b.namespace.as_deref());
                    let res = if f.base_type() == "collection" {
                        v.draw(&toks, &[Kind::Deck, Kind::Table, Kind::Entity])
                    } else {
                        v.value(&f.ty, &toks)
                    };
                    if let Err(e) = res {
                        self.r
                            .push(item.err(format!("default of `{}`: {e}", f.name)));
                    }
                }
            }
        }
    }

    fn entities(&mut self) {
        for def in defs_of(self.m, Kind::Entity) {
            let Some(b) = def.block() else { continue };
            let ns = b.namespace.as_deref();
            if let Some(parent) = b.arg_after("extends") {
                match self.m.resolve_kind(ns, parent, &[Kind::Entity]) {
                    Ok(_) => {
                        if let Some(cycle) = self.extends_cycle(def, Kind::Entity) {
                            self.r.push(b.err(format!("`extends` cycle: {cycle}")));
                        }
                    }
                    Err(e) => self.r.push(b.err(e)),
                }
            } else if !b.args.is_empty() {
                self.r
                    .push(b.err(format!("unexpected `{}` in the entity header", b.args_text)));
            }
            for item in &b.items {
                let (marker, row) = item.marker();
                if marker == crate::syntax::Modifier::Drop {
                    continue;
                }
                self.component_row(&row, ns);
            }
        }
    }

    /// Checks a component row and, for a component with a `label` field and
    /// a map field, the label in that map (D 5.1).
    fn component_row(&mut self, item: &RawItem, ns: Option<&str>) {
        let row = match self.values(ns).row(item) {
            Ok(row) => row,
            Err(e) => {
                self.r.push(item.err(e));
                return;
            }
        };
        if row.component == "render"
            && let Some(t) = row.get("tile")
            && let Ok(full) = self.m.resolve_tile(ns, t)
        {
            self.used_tiles.insert(full);
        }
        let Some(def) = self.m.defs.get(&row.component) else {
            return;
        };
        let fields = component_fields(def);
        let maps: Vec<&str> = fields
            .iter()
            .filter(|f| f.base_type() == "name")
            .filter_map(|f| row.get(&f.name))
            .filter(|v| self.m.resolve(ns, v).is_ok_and(|d| d.kind == Kind::Map))
            .collect();
        let [map] = maps.as_slice() else { return };
        let map_full = self.m.resolve(ns, map).unwrap().full.clone();
        let Some(drawn) = self.drawn.get(&map_full) else {
            return;
        };
        for f in fields.iter().filter(|f| f.base_type() == "label") {
            if let Some(label) = row.get(&f.name)
                && !drawn.labels.contains(label)
            {
                self.r.push(item.err(format!(
                    "`{}.{}`: map `{map_full}` has no label `{label}`",
                    row.component, f.name
                )));
            }
        }
    }

    fn extends_cycle(&self, def: &Def, kind: Kind) -> Option<String> {
        let mut seen = vec![def.full.clone()];
        let mut cur = def;
        while let Some(b) = cur.block() {
            let parent = b.arg_after("extends")?;
            let next = self
                .m
                .resolve_kind(b.namespace.as_deref(), parent, &[kind])
                .ok()?;
            seen.push(next.full.clone());
            if next.full == def.full {
                return Some(seen.join(" → "));
            }
            if seen[..seen.len() - 1].contains(&next.full) {
                return None;
            }
            cur = next;
        }
        None
    }

    fn maps(&mut self) {
        let defs: Vec<&Def> = self
            .m
            .defs
            .values()
            .filter(|d| matches!(d.kind, Kind::Map | Kind::Prefab))
            .collect();
        for def in &defs {
            let Some(b) = def.block() else { continue };
            if b.has_arg("extends") {
                continue;
            }
            let drawn = self.drawing(b);
            self.drawn.insert(def.full.clone(), drawn);
        }
        // extending maps get their base's drawing and labels (D 8.10)
        for def in defs {
            let Some(b) = def.block() else { continue };
            let Some(base) = b.arg_after("extends") else {
                continue;
            };
            if !b.drawing.is_empty() {
                self.r.push(b.err(
                    "an extending map takes its base's drawing; it cannot have its own (D 8.10)",
                ));
            }
            let base_def = match self
                .m
                .resolve_kind(b.namespace.as_deref(), base, &[Kind::Map])
            {
                Ok(d) => d,
                Err(e) => {
                    self.r.push(b.err(e));
                    continue;
                }
            };
            if let Some(cycle) = self.extends_cycle(def, Kind::Map) {
                self.r.push(b.err(format!("`extends` cycle: {cycle}")));
                continue;
            }
            let mut labels = self
                .drawn
                .get(&base_def.full)
                .map(|d| d.labels.clone())
                .unwrap_or_default();
            let (w, h) = self
                .drawn
                .get(&base_def.full)
                .map(|d| (d.width, d.height))
                .unwrap_or((0, 0));
            for item in b.sub("legend") {
                if let Some(l) = self.legend_row(item, b) {
                    labels.extend(l);
                }
            }
            self.drawn.insert(
                def.full.clone(),
                Drawn {
                    width: w,
                    height: h,
                    labels,
                },
            );
        }
    }

    /// Reads a drawn map or prefab: size, characters and legend (D 8.1–8.9).
    fn drawing(&mut self, b: &RawBlock) -> Drawn {
        let mut d = Drawn::default();
        if b.drawing.is_empty() {
            self.r
                .push(b.err(format!("{} `{}` has no drawing", b.kind, b.name)));
            return d;
        }
        let rows: Vec<Vec<char>> = b.drawing.iter().map(|l| l.chars().collect()).collect();
        let size = b.arg_after("size").map(|s| {
            s.split_once('x')
                .and_then(|(w, h)| Some((w.parse::<usize>().ok()?, h.parse::<usize>().ok()?)))
        });
        match size {
            Some(Some((w, h))) => {
                (d.width, d.height) = (w, h);
                for (i, row) in rows.iter().enumerate() {
                    if row.len() > w {
                        self.r.error(
                            &b.file,
                            b.drawing_line + i,
                            format!("drawing row is {} wide; the size is {w}x{h}", row.len()),
                        );
                    }
                }
                if rows.len() > h {
                    self.r.error(
                        &b.file,
                        b.drawing_line + h,
                        format!("drawing has {} rows; the size is {w}x{h}", rows.len()),
                    );
                }
            }
            Some(None) => self
                .r
                .push(b.err("size is written `WxH`, such as `size 24x4`")),
            None => {
                d.width = rows[0].len();
                d.height = rows.len();
                for (i, row) in rows.iter().enumerate() {
                    if row.len() != d.width {
                        self.r.error(
                            &b.file,
                            b.drawing_line + i,
                            format!(
                                "drawing rows differ in length ({} and {}); give the map a `size`",
                                d.width,
                                row.len()
                            ),
                        );
                        break;
                    }
                }
            }
        }
        let mut legend: BTreeMap<char, BTreeSet<String>> = BTreeMap::new();
        legend.insert(' ', BTreeSet::new());
        for item in b.sub("legend") {
            match glyph_char(item) {
                Ok((c, _)) => {
                    let labels = self.legend_row(item, b).unwrap_or_default();
                    legend.insert(c, labels);
                }
                Err(e) => self.r.push(item.err(e)),
            }
        }
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.iter().enumerate() {
                let line = b.drawing_line + y;
                if is_joining(*c) {
                    self.r.error(&b.file, line, format!("combining character, joiner or variation selector in the drawing at column {} (D 8.1)", x + 1));
                    continue;
                }
                if c.width().unwrap_or(1) > 1 {
                    self.r.warning(
                        &b.file,
                        line,
                        format!(
                            "wide character `{c}` at column {} breaks the drawing's alignment",
                            x + 1
                        ),
                    );
                }
                match legend.get(c) {
                    Some(labels) => d.labels.extend(labels.iter().cloned()),
                    None => self.r.error(
                        &b.file,
                        line,
                        format!(
                            "unknown character `{c}` at row {}, column {}: it is not in the legend",
                            y + 1,
                            x + 1
                        ),
                    ),
                }
            }
        }
        let mut seen_at = BTreeSet::new();
        for item in b.sub("at") {
            let pos = item.key();
            if !is_pos(pos) {
                self.r.push(item.err(format!(
                    "an `at:` row starts with a position `X,Y`, not `{pos}`"
                )));
                continue;
            }
            let (x, y) = pos
                .split_once(',')
                .map(|(x, y)| (x.parse::<usize>().unwrap(), y.parse::<usize>().unwrap()))
                .unwrap();
            if x >= d.width || y >= d.height {
                self.r.push(item.err(format!(
                    "position {pos} is outside the {}x{} map",
                    d.width, d.height
                )));
            }
            if !seen_at.insert(pos.to_string()) {
                self.r.push(item.err(format!("second `at:` row for {pos}")));
            }
            if let Some(labels) = self.place_row(&item.shift(1), b) {
                d.labels.extend(labels);
            }
        }
        for item in b.sub("vars") {
            if !names::is_name(item.key()) || item.tokens.len() < 2 {
                self.r.push(item.err("a map variable is `- NAME value`"));
            }
        }
        d
    }

    /// Checks a legend row and returns the labels it gives.
    fn legend_row(&mut self, item: &RawItem, b: &RawBlock) -> Option<BTreeSet<String>> {
        let (_, rest) = glyph_char(item).ok()?;
        self.place_row(&rest, b)
    }

    /// `[TILE] [LAYER TILE …] [with …] [as [local] LABEL] [wire LABEL]`
    /// (D 8.2, D 8.9).
    fn place_row(&mut self, rest: &RawItem, b: &RawBlock) -> Option<BTreeSet<String>> {
        let ns = rest.namespace.as_deref();
        let words: Vec<&Token> = rest.tokens.iter().collect();
        let kw =
            |w: &Token| !w.quoted && ["with", "as", "wire", "height"].contains(&w.text.as_str());
        let tile_end = words.iter().position(|w| kw(w)).unwrap_or(words.len());
        let mut ok = true;
        // the tile part: `TILE`, `TILE LAYER TILE …` or `LAYER TILE …`
        let tiles = &words[..tile_end];
        let pairs_from = tiles.len() % 2;
        for (i, w) in tiles.iter().enumerate() {
            let is_layer = i >= pairs_from && (i - pairs_from).is_multiple_of(2);
            if is_layer {
                if let Err(e) = self.m.resolve_kind(ns, &w.text, &[Kind::Layer]) {
                    self.r
                        .push(rest.err(format!("`{}` is not a terrain layer: {e}", w.text)));
                    ok = false;
                }
            } else if w.text != "none" {
                match names::tile_name(&w.text) {
                    Ok(t) if matches!(t.index, Some(Index::Range(..))) => {
                        self.r.push(rest.err(format!(
                            "`{}`: a legend produces one tile, not a range (D 7.4)",
                            w.text
                        )));
                        ok = false;
                    }
                    Ok(_) => match self.m.resolve_tile(ns, &w.text) {
                        Ok(full) => {
                            self.used_tiles.insert(full);
                        }
                        Err(e) => {
                            self.r.push(rest.err(e));
                            ok = false;
                        }
                    },
                    Err(e) => {
                        self.r.push(rest.err(e));
                        ok = false;
                    }
                }
            }
        }
        let mut labels = BTreeSet::new();
        let mut i = tile_end;
        while i < words.len() {
            let end = (i + 1..words.len())
                .find(|&j| kw(words[j]))
                .unwrap_or(words.len());
            let args: Vec<Token> = words[i + 1..end].iter().map(|t| (*t).clone()).collect();
            match words[i].text.as_str() {
                "with" => {
                    if let Err(e) = self
                        .values(ns)
                        .draw(&args, &[Kind::Entity, Kind::Deck, Kind::Table])
                    {
                        self.r.push(rest.err(format!("`with`: {e}")));
                        ok = false;
                    }
                    // an entity label given as an override (`with LIFT label GATE_A`)
                    if let Some(p) = args.iter().position(|t| t.text == "label") {
                        let l = args
                            .get(p + 1)
                            .filter(|t| t.text == "local")
                            .map_or(p + 1, |_| p + 2);
                        if let Some(t) = args.get(l) {
                            labels.insert(t.text.clone());
                        }
                    }
                }
                "height" => {
                    if !matches!(args.as_slice(), [n] if n.text.parse::<i64>().is_ok()) {
                        self.r.push(
                            rest.err("`height` takes a whole number: the cell's own level (D 8.2)"),
                        );
                        ok = false;
                    }
                }
                "as" | "wire" => {
                    let name = match args.as_slice() {
                        [l] => l,
                        [local, l] if local.text == "local" => l,
                        _ => {
                            self.r.push(rest.err(format!(
                                "`{}` takes one label, optionally `local`",
                                words[i].text
                            )));
                            ok = false;
                            i = end;
                            continue;
                        }
                    };
                    if !names::is_name(&name.text) {
                        self.r
                            .push(rest.err(format!("`{}` is not a label NAME", name.text)));
                        ok = false;
                    } else if words[i].text == "as" {
                        labels.insert(name.text.clone());
                    }
                }
                _ => unreachable!(),
            }
            i = end;
        }
        let _ = b;
        ok.then_some(labels)
    }

    /// A label must not be a general name that lookup would find (D 2.1).
    fn labels(&mut self) {
        let mut errors = Vec::new();
        for (map, drawn) in &self.drawn {
            let def = &self.m.defs[map];
            let ns = def.block().and_then(|b| b.namespace.as_deref());
            for l in &drawn.labels {
                if let Ok(other) = self.m.resolve(ns, l) {
                    errors.push(crate::error::Diagnostic::error(
                        &def.file,
                        def.line,
                        format!(
                            "label `{l}` of map `{map}` has the same name as the {} `{}` ({})",
                            other.kind,
                            other.full,
                            other.place()
                        ),
                    ));
                }
            }
        }
        for e in errors {
            self.r.push(e);
        }
    }

    fn game(&mut self, main: &str) {
        let named: Vec<&RawBlock> = self.m.games.iter().filter(|g| !g.name.is_empty()).collect();
        if named.len() > 1 {
            self.r.push(named[1].err(format!(
                "second named `game` block (the first is at {}:{})",
                named[0].file, named[0].line
            )));
        }
        for g in &self.m.games {
            for item in &g.items {
                if names::is_vocabulary(item.key()) {
                    if g.name.is_empty() {
                        self.r.push(item.err(format!(
                            "`{}`: only the main file's named `game` block has engine fields",
                            item.key()
                        )));
                    } else if !GAME_FIELDS.contains(&item.key()) {
                        self.r
                            .push(item.err(format!("unknown `game` field `{}`", item.key())));
                    }
                } else {
                    self.component_row(item, g.namespace.as_deref());
                }
            }
        }
        let Some(g) = named.first().copied() else {
            self.r.error(
                main,
                0,
                "no named `game` block: the main file names the game with `game NAME` (D 3.3)",
            );
            return;
        };
        let ns = g.namespace.as_deref();
        let mut fields: BTreeMap<String, RawItem> = BTreeMap::new();
        // the short form `game NAME start TOWN at START` (D 3.3)
        let header = RawItem::new(&g.file, g.line, g.namespace.clone(), &g.args_text).ok();
        if let Some(h) = header.filter(|h| !h.tokens.is_empty()) {
            let at = h
                .tokens
                .iter()
                .position(|t| t.is("at"))
                .unwrap_or(h.tokens.len());
            if h.key() == "start" {
                fields.insert(
                    "start".into(),
                    RawItem::new(&g.file, g.line, g.namespace.clone(), h.span(0, at)).unwrap(),
                );
            } else {
                self.r
                    .push(g.err(format!("unexpected `{}` in the game header", h.key())));
            }
            if at < h.tokens.len() {
                fields.insert("at".into(), h.shift(at));
            }
        }
        for item in g.items.iter().filter(|i| names::is_vocabulary(i.key())) {
            fields.insert(item.key().to_string(), item.clone());
        }
        let one = |item: &RawItem| -> Option<String> {
            match item.tokens.len() {
                2 => Some(item.tokens[1].text.clone()),
                _ => None,
            }
        };
        let mut start_map = None;
        match fields.get("start") {
            None => self
                .r
                .push(g.err("no `start`: the game cannot be started as a new game (D 3.3)")),
            Some(item) => match one(item) {
                None => self
                    .r
                    .push(item.err("`start` takes a map, a deck or a table")),
                Some(s) => match self
                    .m
                    .resolve_kind(ns, &s, &[Kind::Map, Kind::Deck, Kind::Table])
                {
                    Ok(d) if d.kind == Kind::Map => start_map = Some(d.full.clone()),
                    Ok(_) => {}
                    Err(e) => self.r.push(item.err(format!("`start`: {e}"))),
                },
            },
        }
        let at = fields.get("at").cloned();
        match (&at, &start_map) {
            (Some(item), Some(map)) => self.search(&item.shift(1), map),
            (None, Some(map))
                if self
                    .drawn
                    .get(map)
                    .is_some_and(|d| !d.labels.contains("START")) =>
            {
                self.r.push(g.err(format!(
                    "no `at` and the start map `{map}` has no label `START` (D 3.3)"
                )));
            }
            _ => {}
        }
        let refs: &[(&str, &[Kind])] = &[
            ("title", &[Kind::Menu]),
            ("naming", &[Kind::Query]),
            ("neighbors", &[Kind::Query]),
            ("walk", &[Kind::Command]),
            ("walk_stop", &[Kind::Query]),
            ("walk_avoid", &[Kind::Query]),
            ("leader", &[Kind::Query]),
            ("rest", &[Kind::Command]),
            ("follow_ai", &[Kind::Ai]),
            ("music", &[Kind::Query]),
            ("tension", &[Kind::Query]),
        ];
        // `pace 100ms`: a time above 0, and the `rest` command it runs
        if let Some(item) = fields.get("pace") {
            match one(item).as_deref().and_then(crate::rt::world::time_ms) {
                Some(ms) if ms > 0 => {
                    if !fields.contains_key("rest") {
                        self.r.push(item.err(
                            "`pace` runs the `game` block's `rest` command, and the game has none (M 6.1.2)",
                        ));
                    }
                }
                _ => self
                    .r
                    .push(item.err("`pace` takes a time above 0 such as `100ms` (D 3.3)")),
            }
        }
        if let Some(item) = fields.get("follow_distance")
            && one(item)
                .and_then(|w| w.parse::<i64>().ok())
                .is_none_or(|n| n < 1)
        {
            self.r
                .push(item.err("`follow_distance` takes a number of at least 1 (D 3.3)"));
        }
        for (field, kinds) in refs {
            if let Some(item) = fields.get(*field) {
                match one(item) {
                    Some(n) => {
                        if let Err(e) = self.m.resolve_kind(ns, &n, kinds) {
                            self.r.push(item.err(format!("`{field}`: {e}")));
                        }
                    }
                    None => self.r.push(item.err(format!("`{field}` takes one NAME"))),
                }
            }
        }
        // `music`: `query Q() -> name` (D 12.8), `tension`: `query Q() ->
        // number` (D 12.12)
        for (field, gives) in [
            ("music", "a song's name or `none` (D 12.8)"),
            ("tension", "a number from 0 to 100 (D 12.12)"),
        ] {
            if let Some(item) = fields.get(field)
                && let Some(n) = one(item)
                && let Ok(d) = self.m.resolve_kind(ns, &n, &[Kind::Query])
                && let crate::model::Source::Decl(decl) = &d.source
                && let crate::rs::ast::ItemKind::Function { params, ret, .. } = &decl.item.kind
            {
                if params.iter().any(|p| p.default.is_none()) {
                    self.r.push(item.err(format!(
                        "`{field}`: `{n}` takes no parameters; it gives {gives}"
                    )));
                } else if field == "tension"
                    && ret.as_ref().is_none_or(|r| r.to_string() != "number")
                {
                    self.r
                        .push(item.err(format!("`{field}`: `{n}` gives {gives}")));
                }
            }
        }
        // `neighbors`: `query Q(m: name) -> list name` (D 3.3)
        if let Some(item) = fields.get("neighbors")
            && let Some(n) = one(item)
            && let Ok(d) = self.m.resolve_kind(ns, &n, &[Kind::Query])
            && let crate::model::Source::Decl(decl) = &d.source
            && let crate::rs::ast::ItemKind::Function { params, ret, .. } = &decl.item.kind
        {
            let fits = matches!(params.as_slice(), [p] if p.ty.base == "name")
                && ret.as_ref().is_some_and(|r| r.to_string() == "list name");
            if !fits {
                self.r.push(item.err(format!(
                    "`neighbors`: `{n}` must be `query {n}(m: name) -> list name` (D 3.3)"
                )));
            }
        }
        if let Some(item) = fields.get("keys") {
            match one(item) {
                Some(n) if self.context(ns, &n).is_some() => {}
                Some(n) => self
                    .r
                    .push(item.err(format!("`keys`: no key context `{n}`"))),
                None => self.r.push(item.err("`keys` takes one context NAME")),
            }
        }
        // `layout` rows, each with an optional `when` (D 11.1)
        let layout_rows: Vec<&RawItem> = g.items.iter().filter(|i| i.key() == "layout").collect();
        let mut plain = 0;
        for item in &layout_rows {
            match item.word(1) {
                Some(n) => {
                    if let Err(e) = self.m.resolve_kind(ns, n, &[Kind::Layout]) {
                        self.r.push(item.err(format!("`layout`: {e}")));
                    }
                }
                None => self.r.push(item.err("`layout` takes a layout's NAME")),
            }
            match item.tokens.iter().position(|t| t.is("when")) {
                Some(at) => {
                    let words: Vec<&str> = item.tokens[at + 1..]
                        .iter()
                        .map(|t| t.text.as_str())
                        .collect();
                    if let Err(e) = crate::model::layout_cond(&words) {
                        self.r
                            .push(item.err(format!("`layout ... when`: {e} (D 11.1)")));
                    }
                }
                None if item.tokens.len() > 2 => self.r.push(
                    item.err("`layout NAME` takes nothing more than `when CONDITION` (D 11.1)"),
                ),
                None => plain += 1,
            }
        }
        if layout_rows.len() > 1 && plain != 1 {
            self.r.push(g.err(format!(
                "of several `layout` rows exactly one has no `when`, here {plain} (D 11.1)"
            )));
        }
        if !fields.contains_key("layout") {
            let layouts: Vec<&str> = defs_of(self.m, Kind::Layout)
                .map(|d| d.full.as_str())
                .collect();
            if layouts.len() > 1 {
                self.r.push(g.err(format!(
                    "several layouts ({}) and no `layout` field to choose one (D 11.1)",
                    layouts.join(", ")
                )));
            }
        }
        // seats, party and leash (D 3.3)
        let mut upper = 1;
        if let Some(item) = fields.get("seats") {
            match one(item).as_deref().and_then(crate::rt::world::seat_range) {
                Some((a, b)) if (1..=8).contains(&a) && (1..=8).contains(&b) && a <= b => upper = b,
                _ => self.r.push(
                    item.err("`seats` is a range `a..b` from 1 to 8 with `a` at most `b` (D 3.3)"),
                ),
            }
        }
        for (field, values) in [("party", ["switch", "each"]), ("leash", ["on", "off"])] {
            if let Some(item) = fields.get(field)
                && !one(item).is_some_and(|v| values.contains(&v.as_str()))
            {
                self.r.push(item.err(format!(
                    "`{field}` is `{}` or `{}` (D 3.3)",
                    values[0], values[1]
                )));
            }
        }
        if upper == 1
            && let Some(item) = fields
                .get("leash")
                .filter(|i| one(i).as_deref() == Some("on"))
        {
            self.r
                .push(item.warn("`leash on` in a one-seat game does nothing (D 3.3)"));
        }
        for def in defs_of(self.m, Kind::Entity) {
            let Some(b) = def.block() else { continue };
            for item in b.items.iter().filter(|i| i.key() == "seat") {
                if !one(item)
                    .and_then(|v| v.parse::<u8>().ok())
                    .is_some_and(|n| (1..=upper).contains(&n))
                {
                    self.r.push(item.err(format!("`seat` is a seat number from 1 to the game's `seats` upper bound {upper} (D 5.3)")));
                }
            }
        }
        for (field, lo, hi) in [
            ("call_depth", 32, 4096),
            ("loop_steps", 10_000, i64::MAX),
            ("seed", i64::MIN, i64::MAX),
            ("masking", i64::MIN, i64::MAX),
        ] {
            if let Some(item) = fields.get(field) {
                match one(item).and_then(|v| v.parse::<i64>().ok()) {
                    Some(n) if (lo..=hi).contains(&n) => {}
                    _ if field == "call_depth" => self
                        .r
                        .push(item.err("`call_depth` is a number from 32 to 4096")),
                    _ if field == "loop_steps" => self
                        .r
                        .push(item.err("`loop_steps` is a number of at least 10000")),
                    _ => self.r.push(item.err(format!("`{field}` takes a number"))),
                }
            }
        }
    }

    /// A key context by reference.
    fn context(&self, ns: Option<&str>, name: &str) -> Option<String> {
        names::candidates(ns, name)
            .into_iter()
            .find(|c| self.m.contexts.contains_key(c))
    }

    /// A data search `KOHDE [near [ANKKURI] [ETÄISYYS]]` or
    /// `SIIRTYMÄ from ANKKURI` on map `map` (D 8.8).
    fn search(&mut self, item: &RawItem, map: &str) {
        let ns = item.namespace.as_deref();
        let words: Vec<&str> = item.tokens.iter().map(|t| t.text.as_str()).collect();
        let drawn = self.drawn.get(map);
        let label_or_set = |c: &Self, w: &str| -> Result<(), String> {
            if drawn.is_some_and(|d| d.labels.contains(w)) {
                return Ok(());
            }
            match c.m.resolve(ns, w) {
                Ok(d) if matches!(d.kind, Kind::Tile | Kind::Tileset) => Ok(()),
                Ok(d) => Err(format!(
                    "`{w}` is a {} ({}), not a label, tile or tileset",
                    d.kind,
                    d.place()
                )),
                Err(_)
                    if names::tile_name(w).is_ok_and(|t| {
                        c.m.kind(&names::qualify(ns, &t.base)) == Some(Kind::Tile)
                    }) =>
                {
                    Ok(())
                }
                Err(_) if drawn.is_some() => Err(format!(
                    "map `{map}` has no label `{w}`, and no tile or tileset has that name"
                )),
                // a generated map's labels are the generator's (RS 8.1): the
                // start search finds them, or fails, when the map is made
                Err(_) if c.m.defs.get(map).is_some_and(|d| d.block().is_none()) => Ok(()),
                Err(e) => Err(e),
            }
        };
        let res = match words.as_slice() {
            [] => Err("`at` needs a target".to_string()),
            [w, ..] if is_pos(w) => match drawn {
                Some(d) => {
                    let (x, y) = w
                        .split_once(',')
                        .map(|(x, y)| (x.parse::<usize>().unwrap(), y.parse::<usize>().unwrap()))
                        .unwrap();
                    if x < d.width && y < d.height {
                        Ok(())
                    } else {
                        Err(format!(
                            "{w} is outside the {}x{} map `{map}`",
                            d.width, d.height
                        ))
                    }
                }
                None => Ok(()),
            },
            [_, rest @ ..] if rest.contains(&"from") => {
                let anchor = rest
                    .iter()
                    .position(|w| *w == "from")
                    .and_then(|i| rest.get(i + 1));
                match anchor {
                    Some(a) => label_or_set(self, a),
                    None => Err("`from` needs an anchor label".into()),
                }
            }
            [target, rest @ ..] => label_or_set(self, target).and_then(|_| match rest {
                [] => Ok(()),
                ["near", tail @ ..] => {
                    let anchor = tail.iter().find(|w| !is_int(w) && !fields::is_range(w));
                    match anchor {
                        Some(a) if drawn.is_some_and(|d| !d.labels.contains(*a)) => {
                            Err(format!("`near`: map `{map}` has no label `{a}`"))
                        }
                        _ => Ok(()),
                    }
                }
                _ => Err(format!("unexpected `{}` after the target", rest.join(" "))),
            }),
        };
        if let Err(e) = res {
            self.r.push(item.err(format!("`at`: {e}")));
        }
    }

    fn settings(&mut self, main: &str) {
        let settings = self.m.settings();
        for (key, item) in settings {
            let v = item.rest(1);
            let bad = match key.as_str() {
                k if !SETTINGS.contains(&k) => Some(format!("unknown setting `{k}`")),
                "language" | "style" if !names::is_vocabulary(v) => {
                    Some(format!("`{key}` takes a lower-case name"))
                }
                "round" | "external_timeout" if !is_time(v) => {
                    Some(format!("`{key}` takes a time such as `500ms` or `1s`"))
                }
                "external" if !["ask", "all", "none"].contains(&v) => {
                    Some("`external` is ask, all or none".into())
                }
                "mouse" if !["on", "off"].contains(&v) => Some("`mouse` is on or off".into()),
                "targeting" if !["cursor", "list", "auto"].contains(&v) => {
                    Some("`targeting` is cursor, list or auto".into())
                }
                // `pace 1.5x` slows the pace (D 3.2)
                "pace"
                    if !item.word(1).is_some_and(|w| {
                        w.strip_suffix('x')
                            .and_then(|n| n.parse::<f64>().ok())
                            .is_some_and(|f| f > 0.0)
                    }) =>
                {
                    Some("`pace` takes a factor such as `1.5x` (D 3.2)".into())
                }
                "latch" if !["on", "off"].contains(&v) => Some("`latch` is on or off".into()),
                "speech" if !["on", "off", "all"].contains(&v) => {
                    Some("`speech` is off, on or all".into())
                }
                k if k == "volume" || k.starts_with("volume_") => {
                    let ok = item.tokens.len() == 2
                        && v.strip_suffix('%')
                            .and_then(|n| n.parse::<u32>().ok())
                            .is_some_and(|n| n <= 100);
                    (!ok).then(|| format!("`{k}` takes a share from `0%` to `100%` (D 12.11)"))
                }
                // `hurry 1.5x` or `hurry off` (D 3.2)
                "hurry"
                    if !item.word(1).is_some_and(|w| {
                        w == "off"
                            || w.strip_suffix('x')
                                .and_then(|n| n.parse::<f64>().ok())
                                .is_some_and(|f| f > 0.0)
                    }) =>
                {
                    Some("`hurry` takes a factor such as `1.5x`, or `off` (D 3.2)".into())
                }
                "idle" if !item.word(1).is_some_and(is_time) => {
                    Some("`idle` starts with a time: `idle 4s [ai] [COMMAND]`".into())
                }
                _ => None,
            };
            if let Some(msg) = bad {
                self.r.push(item.err(msg));
            }
        }
        if self.m.named_game().is_none() {
            return;
        }
        for key in ["style", "language"] {
            if !settings.contains_key(key) {
                self.r.error(
                    main,
                    0,
                    format!("missing setting `{key}`: the engine does not guess it (D 3.2)"),
                );
            }
        }
        if let Some(lang) = settings.get("language").map(|i| i.rest(1))
            && !self.m.languages.iter().any(|f| f.language == lang)
        {
            let item = &settings["language"];
            self.r.push(item.warn(format!(
                "no language file has `language {lang}`: every text shows as its key"
            )));
        }
        if let Some(style) = settings.get("style").map(|i| i.rest(1)) {
            let has = self.m.section_rows("tiles.glyphs").next().is_none()
                || self.m.sections.iter().any(|b| {
                    b.kind == "tiles.glyphs" && b.args.first().is_some_and(|a| a.text == style)
                });
            if !has {
                self.r.push(settings["style"].warn(format!(
                    "no `tiles.glyphs {style}` section: every tile uses the default look"
                )));
            }
        }
    }

    /// The `profile` blocks (D 3.5): one named one, the game's name, and
    /// rows that are components.
    fn profiles(&mut self) {
        let game = self.m.named_game().map(|g| g.name.clone());
        let named: Vec<&RawBlock> = self
            .m
            .profiles
            .iter()
            .filter(|b| !b.name.is_empty())
            .collect();
        for b in named.iter().skip(1) {
            self.r.error(
                &b.file,
                b.line,
                format!(
                    "a second named `profile` block `{}`: a game has one (D 3.5)",
                    b.name
                ),
            );
        }
        if let (Some(b), Some(g)) = (named.first(), game.as_deref())
            && b.name != g
        {
            self.r.error(
                &b.file,
                b.line,
                format!(
                    "the `profile` block is named after the game: `profile {g}`, not `{}` (D 3.5)",
                    b.name
                ),
            );
        }
        for b in self.m.profiles.clone() {
            for item in b.items.iter().filter(|i| !names::is_vocabulary(i.key())) {
                self.component_row(item, b.namespace.as_deref());
            }
        }
    }

    /// The `autosave` section's rows (D 3.4).
    fn autosave(&mut self) {
        for (_, item) in self.m.section_rows("autosave") {
            let (_, item) = item.marker();
            let words: Vec<&str> = item.tokens.iter().map(|t| t.text.as_str()).collect();
            let count = |w: Option<&&str>| w.is_some_and(|w| w.parse::<u32>().is_ok());
            let bad = match words.as_slice() {
                ["slots", rest @ ..] if rest.len() != 1 || !count(rest.first()) => {
                    Some("`slots` takes a count: `slots 0`, `slots 1` or `slots N` (D 3.4)")
                }
                ["manual", rest @ ..] if rest.len() != 1 || !count(rest.first()) => {
                    Some("`manual` takes a count, 0 for none (D 3.4)")
                }
                ["quit", rest @ ..] if !matches!(rest, ["save"] | ["none"]) => {
                    Some("`quit` is save or none (D 3.4)")
                }
                ["on", "input"] => None,
                ["on", "input", "every", n] if n.parse::<u32>().is_ok_and(|n| n >= 1) => None,
                ["on", "input", ..] => Some("`on input` takes `every N` with N at least 1 (D 3.4)"),
                ["on", "scene" | "checkpoint" | "arrive"] => None,
                ["on", ..] => Some("`on` is input, scene, checkpoint or arrive (D 3.4)"),
                ["slots" | "manual" | "quit", ..] => None,
                [k, ..] => {
                    self.r
                        .push(item.err(format!("unknown `autosave` row `{k}` (D 3.4)")));
                    continue;
                }
                [] => None,
            };
            if let Some(msg) = bad {
                self.r.push(item.err(msg.to_string()));
            }
        }
    }

    fn tiles_section(&mut self) {
        for (_, item) in self.m.section_rows("tiles") {
            let (_, row) = item.marker();
            let mut i = 1;
            while i < row.tokens.len() {
                let prop = row.tokens[i].text.as_str();
                let end = (i + 1..row.tokens.len())
                    .find(|&j| {
                        ["blocks", "only", "lit", "forget", "height", "effect"]
                            .contains(&row.tokens[j].text.as_str())
                    })
                    .unwrap_or(row.tokens.len());
                let args = &row.tokens[i + 1..end];
                let res = match prop {
                    "blocks" => self.values(row.namespace.as_deref()).blocks(args),
                    "only" if !args.is_empty() && args.iter().all(|a| names::is_name(&a.text)) => {
                        Ok(())
                    }
                    "only" => Err("`only` lists movement modes in upper case".to_string()),
                    "lit" | "forget"
                        if args.is_empty()
                            || (args.len() == 1
                                && ["true", "false"].contains(&args[0].text.as_str())) =>
                    {
                        Ok(())
                    }
                    "lit" | "forget" => {
                        Err(format!("`{prop}` is a flag: `{prop}` or `{prop} false`"))
                    }
                    "height"
                        if args.len() == 1
                            && (args[0].text == "index" || args[0].text.parse::<i64>().is_ok()) =>
                    {
                        Ok(())
                    }
                    "height" => {
                        Err("`height` takes a whole number level or `index` (D 7.5)".to_string())
                    }
                    // `effect KIND SOUND`: the tile's own sound for a kind,
                    // or for `play` of a sound (D 12.7)
                    "effect" if args.len() == 2 => {
                        let ns = row.namespace.as_deref();
                        self.m
                            .resolve_kind(ns, &args[0].text, &[Kind::Sound, Kind::Sfx])
                            .and_then(|_| self.m.resolve_kind(ns, &args[1].text, &[Kind::Sfx]))
                            .map(|_| ())
                    }
                    "effect" => Err("`effect` is `effect KIND SOUND` (D 12.7)".to_string()),
                    p => Err(format!(
                        "unknown tile property `{p}` (blocks, only, lit, forget, height, effect; the look is in `tiles.glyphs`)"
                    )),
                };
                if let Err(e) = res {
                    self.r.push(item.err(e));
                }
                i = end;
            }
        }
    }

    /// `maps.theme` and `areas.labels` belong to the paper presentation
    /// (D 9.6): with another style word they are load errors.
    fn paper_sections(&mut self) {
        for b in self
            .m
            .sections
            .iter()
            .filter(|b| b.kind == "maps.theme" || b.kind == "areas.labels")
        {
            if b.args.first().is_none_or(|a| a.text != "paper") {
                self.r.push(b.err(format!(
                    "`{}` belongs to the paper presentation: write `{} paper` (D 9.6)",
                    b.kind, b.kind
                )));
            }
        }
    }

    fn style(&mut self) {
        for (_, item) in self.m.section_rows("colors") {
            let (_, row) = item.marker();
            if !row.word(1).is_some_and(is_hex) || row.tokens.len() != 2 {
                self.r.push(
                    item.err("a color is `- NAME hex`, with six lower-case hex digits and no `#`"),
                );
            }
        }
        for b in self.m.sections.iter().filter(|b| b.kind == "tiles.glyphs") {
            let presentation = b.args.first().map(|t| t.text.as_str()).unwrap_or("");
            if presentation.is_empty() {
                self.r
                    .push(b.err("`tiles.glyphs` names its presentation: `tiles.glyphs ascii`"));
                continue;
            }
            // paper rows are for tools, and their names are tiles or entities (D 9.6)
            if presentation == "paper" {
                continue;
            }
            let ns = b.namespace.as_deref();
            for item in &b.items {
                let (_, row) = item.marker();
                let tile = row.key();
                if tile != "default" {
                    match names::tile_name(tile) {
                        Ok(t) => {
                            if let Ok(full) = self.m.resolve_tile(ns, tile) {
                                self.used_tiles.insert(full);
                            }
                            if row.word(1) == Some("series")
                                && !matches!(t.index, Some(Index::Range(_, Some(_))))
                            {
                                self.r.push(item.err("a series row needs a closed index range such as `GLYPH.NKI.1..36` (D 9.2)"));
                            }
                        }
                        Err(e) => {
                            self.r.push(item.err(e));
                            continue;
                        }
                    }
                }
                if presentation != "ascii" {
                    continue;
                }
                let rest = row.shift(1);
                let colors_from = if rest.key() == "series" {
                    if !rest.tokens.get(1).is_some_and(|t| t.quoted) {
                        self.r.push(
                            item.err("`series` takes the characters in quotes: `series \"&*+?\"`"),
                        );
                    }
                    2
                } else {
                    match glyph_char(&rest) {
                        Ok((c, _)) if is_joining(c) => {
                            self.r.push(item.err("combining character, joiner or variation selector as a glyph (D 9.2)"));
                        }
                        Ok((c, _)) if c.width().unwrap_or(1) > 1 => self
                            .r
                            .push(item.warn(format!("wide character `{c}` as a glyph"))),
                        Ok(_) => {}
                        Err(e) => self.r.push(item.err(e)),
                    }
                    if rest.text.starts_with("' '") { 2 } else { 1 }
                };
                let words: Vec<&str> = rest
                    .tokens
                    .iter()
                    .skip(colors_from)
                    .map(|t| t.text.as_str())
                    .collect();
                let mut i = 0;
                while i < words.len() {
                    if !["fg", "bg"].contains(&words[i]) {
                        self.r.push(item.err(format!(
                            "unexpected `{}`: expected `fg COLOR` or `bg COLOR`",
                            words[i]
                        )));
                        break;
                    }
                    let mut j = i + 1;
                    while j < words.len() && !["fg", "bg"].contains(&words[j]) {
                        if !is_hex(words[j])
                            && self.m.resolve_kind(ns, words[j], &[Kind::Color]).is_err()
                        {
                            self.r.push(
                                item.err(format!(
                                    "`{}` is not a color name or a hex color",
                                    words[j]
                                )),
                            );
                        }
                        j += 1;
                    }
                    if j == i + 1 {
                        self.r
                            .push(item.err(format!("`{}` needs a color", words[i])));
                    }
                    i = j;
                }
            }
        }
    }

    fn layouts(&mut self) {
        for def in defs_of(self.m, Kind::Layout) {
            let Some(b) = def.block() else { continue };
            let rows: Vec<Vec<char>> = b.drawing.iter().map(|l| l.chars().collect()).collect();
            if rows.is_empty() {
                self.r.push(b.err("a layout needs a drawing of its areas"));
                continue;
            }
            let mut boxes: BTreeMap<char, (usize, usize, usize, usize, usize)> = BTreeMap::new();
            for (y, row) in rows.iter().enumerate() {
                for (x, c) in row.iter().enumerate() {
                    let e = boxes.entry(*c).or_insert((x, y, x, y, 0));
                    *e = (e.0.min(x), e.1.min(y), e.2.max(x), e.3.max(y), e.4 + 1);
                }
            }
            for (c, (x0, y0, x1, y1, n)) in &boxes {
                if (x1 - x0 + 1) * (y1 - y0 + 1) != *n {
                    self.r
                        .push(b.err(format!("area `{c}` is not a rectangle (D 11.1)")));
                }
            }
            let mut legend = BTreeSet::new();
            let mut sources: Vec<String> = Vec::new();
            for item in b.sub("legend") {
                let Ok((c, rest)) = glyph_char(item) else {
                    self.r
                        .push(item.err("a layout legend row starts with the area's character"));
                    continue;
                };
                legend.insert(c);
                if !boxes.contains_key(&c) {
                    self.r
                        .push(item.warn(format!("area `{c}` is not in the drawing")));
                }
                let source = rest.key();
                let name = source.split('(').next().unwrap_or(source);
                if ["hover", "sentence"].contains(&name) && sources.iter().any(|s| s == name) {
                    self.r
                        .push(item.err(format!("a layout has one `{name}` area (D 11.1)")));
                }
                sources.push(name.to_string());
                if name == "tabs" {
                    // a tabs area: panels, docked menus and logs (D 11.1)
                    if rest.tokens.len() < 2 {
                        self.r.push(item.err(format!(
                            "area `{c}`: `tabs` needs one or more panels, menus or logs"
                        )));
                    }
                    for t in rest
                        .tokens
                        .iter()
                        .skip(1)
                        .map(|t| t.text.as_str())
                        .take_while(|w| !w.starts_with("size"))
                    {
                        let tab = t.split('(').next().unwrap_or(t);
                        if let Err(e) = self.m.resolve_kind(
                            item.namespace.as_deref(),
                            tab,
                            &[Kind::Panel, Kind::Menu, Kind::Log],
                        ) {
                            self.r.push(item.err(format!("area `{c}`: {e}")));
                        }
                    }
                } else if name == "menu" {
                    // a docked menu (D 11.1)
                    match rest.word(1) {
                        Some(menu) => {
                            if let Err(e) =
                                self.m
                                    .resolve_kind(item.namespace.as_deref(), menu, &[Kind::Menu])
                            {
                                self.r.push(item.err(format!("area `{c}`: {e}")));
                            }
                        }
                        None => self
                            .r
                            .push(item.err(format!("area `{c}`: `menu` needs the menu's NAME"))),
                    }
                } else if !["map", "hover", "sentence"].contains(&name)
                    && let Err(e) = self.m.resolve_kind(
                        item.namespace.as_deref(),
                        name,
                        &[Kind::Log, Kind::Panel],
                    )
                {
                    self.r.push(item.err(format!("area `{c}`: {e}")));
                }
            }
            for c in boxes.keys().filter(|c| !legend.contains(c)) {
                self.r
                    .push(b.err(format!("area `{c}` of the drawing is not in the legend")));
            }
        }
    }

    fn logs(&mut self) {
        let messages: Vec<&str> = defs_of(self.m, Kind::Message)
            .map(|d| d.full.as_str())
            .collect();
        let selects = |row: &str| {
            messages
                .iter()
                .any(|m| *m == row || m.starts_with(&format!("{row}.")))
        };
        let mut rows: Vec<(String, RawItem)> = Vec::new();
        for def in defs_of(self.m, Kind::Log) {
            if let Some(b) = def.block() {
                rows.extend(b.items.iter().map(|i| (i.key().to_string(), i.clone())));
            }
        }
        for (_, item) in self.m.section_rows("logs") {
            rows.push((item.key().to_string(), item.clone()));
        }
        for (row, item) in rows {
            if row == "SPEECH" {
                continue;
            }
            let found = names::candidates(item.namespace.as_deref(), &row)
                .iter()
                .any(|c| selects(c));
            if !found {
                self.r.push(item.err(format!(
                    "`{row}` is not the start of any message key (D 11.4)"
                )));
            }
        }
    }

    fn texts(&mut self) {
        let languages: BTreeSet<&str> = self
            .m
            .languages
            .iter()
            .map(|f| f.language.as_str())
            .collect();
        for f in &self.m.languages {
            for t in &f.texts {
                if !names::is_name(t.key()) {
                    self.r
                        .push(t.err(format!("text key `{}` is not a NAME", t.key())));
                }
            }
        }
        for lang in languages {
            let texts = self.m.texts(lang);
            for def in defs_of(self.m, Kind::Message) {
                let Some(text) = texts.get(&def.full) else {
                    continue;
                };
                let crate::model::Source::Row(row) = &def.source else {
                    continue;
                };
                let params: Vec<&str> =
                    row.tokens.iter().skip(1).map(|t| t.text.as_str()).collect();
                for p in placeholders(text.rest(1)) {
                    let name = p.split([':', '.']).next().unwrap_or(&p);
                    if !params.contains(&name) {
                        self.r.push(text.err(format!(
                            "`{{{p}}}`: message `{}` has no parameter `{name}` (parameters: {})",
                            def.full,
                            params.join(", ")
                        )));
                    }
                }
            }
            // `{@KEY}` references and their cycles (D 10)
            for (key, text) in &texts {
                for r in refs(text.rest(1)) {
                    if !texts.contains_key(&r) {
                        self.r.push(
                            text.err(format!("`{{@{r}}}`: no text `{r}` in language `{lang}`")),
                        );
                    }
                }
                let mut path = vec![key.clone()];
                if let Some(cycle) = ref_cycle(&texts, key, &mut path) {
                    self.r
                        .push(text.err(format!("text references form a cycle: {cycle}")));
                }
            }
        }
    }

    fn keys(&mut self, calls_pace: bool) {
        let game = self.m.named_game();
        // a paced game: a `pace` field or a `pace()` call (M 6.1.2)
        let paced = calls_pace || game.is_some_and(|g| g.items.iter().any(|i| i.key() == "pace"));
        let upper = game
            .and_then(|g| g.items.iter().find(|i| i.key() == "seats"))
            .and_then(|i| i.word(1))
            .and_then(crate::rt::world::seat_range)
            .map_or(1, |(_, b)| b);
        let base = game
            .and_then(|g| g.items.iter().find(|i| i.key() == "keys"))
            .and_then(|i| i.word(1))
            .and_then(|n| self.context(game.and_then(|g| g.namespace.as_deref()), n));
        for (name, blocks) in &self.m.contexts {
            // keyboard parts (D 11.3): `keys K keyboard N`, part 1 unmarked
            let mut parts: BTreeMap<u8, (&RawBlock, bool)> = BTreeMap::new();
            for b in blocks {
                let part = match keyboard_part(b) {
                    Ok(p) => p,
                    Err(e) => {
                        self.r.push(b.err(e));
                        continue;
                    }
                };
                if b.kind == "pad" && part != 1 {
                    self.r.push(b.err("`keyboard N` is for `keys` sections; pads tell seats apart by device (D 11.3)"));
                    continue;
                }
                if b.kind != "keys" {
                    continue;
                }
                let passthrough = b.has_arg("passthrough");
                if part != 1 {
                    let joins = b.items.iter().any(|i| i.marker().1.key() == "join");
                    let e = parts.entry(part).or_insert((b, false));
                    e.1 |= joins;
                    if b.has_arg("modal") || passthrough {
                        self.r.push(b.err(format!("`modal` and `passthrough` are written on part 1 of context `{name}` only (D 11.3)")));
                    }
                }
            }
            if upper == 1
                && let Some((b, _)) = parts.values().next()
            {
                self.r.push(b.warn(format!(
                    "keyboard parts in a one-seat game: context `{name}` (D 11.3)"
                )));
            }
            if base.as_deref() == Some(name.as_str()) {
                for (part, (b, joins)) in &parts {
                    if !joins {
                        self.r.push(b.warn(format!("keyboard part {part} of the base context `{name}` has no `join` key (D 11.3)")));
                    }
                }
            }
            let mut seen: BTreeMap<String, usize> = BTreeMap::new();
            // keys by their terminal key: `num8` is `8` there (D 11.3)
            let mut terminal: BTreeMap<String, (String, String, usize)> = BTreeMap::new();
            for b in blocks {
                for item in &b.items {
                    let (_, row) = item.marker();
                    let n = match self.action(&row) {
                        Ok(n) => n,
                        Err(e) => {
                            self.r.push(item.err(e));
                            continue;
                        }
                    };
                    if n >= row.tokens.len() {
                        self.r
                            .push(item.err("a key row names the action and then its keys"));
                    }
                    let action = row.span(0, n.min(row.tokens.len())).to_string();
                    // `latch` after the keys makes a command continuous (D 11.3)
                    let latch =
                        row.tokens.len() > n && row.tokens.last().is_some_and(|t| t.is("latch"));
                    let end = if latch {
                        row.tokens.len() - 1
                    } else {
                        row.tokens.len()
                    };
                    if latch {
                        if names::is_vocabulary(row.key()) || n != 1 {
                            self.r.push(item.err(format!("`latch` makes a command continuous, and `{action}` is no command (D 11.3)")));
                        } else if !paced {
                            self.r.push(item.warn(format!("`latch` on `{action}` in a game without a pace: it has no effect (D 11.3)")));
                        }
                    }
                    if paced && row.key() == "repeat" {
                        self.r
                            .push(item.warn("`repeat` is not in use at a pace (M 8)"));
                    }
                    if !paced && row.key() == "stop" {
                        self.r.push(
                            item.warn("`stop` in a game without a pace: it has no effect (D 11.3)"),
                        );
                    }
                    if paced && n == 1 && !names::is_vocabulary(row.key()) && self.asks(&row) {
                        self.r.push(item.warn(format!("`{action}` asks for a parameter, which stops the time at a pace; bind it with its arguments (M 8)")));
                    }
                    for k in &row.tokens[n.min(end)..end] {
                        if let Some(line) = seen.insert(k.text.clone(), item.line) {
                            // also across keyboard parts: whose press would it be?
                            self.r.push(item.err(format!("key `{}` is bound twice in context `{name}` (also line {line}), in one keyboard part or in two (D 11.3)", k.text)));
                            continue;
                        }
                        let key = terminal_key(&k.text);
                        match terminal.get(&key) {
                            Some((other, other_action, line))
                                if *other != k.text && *other_action != action =>
                            {
                                self.r.push(item.warn(format!(
                                    "`{}` and `{other}` (line {line}) are the same key in a terminal, bound to `{action}` and `{other_action}` in context `{name}` (D 11.3)",
                                    k.text
                                )));
                            }
                            Some(_) => {}
                            None => {
                                terminal.insert(key, (k.text.clone(), action.clone(), item.line));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Does the row's command ask a parameter from the player (`from`,
    /// `aim`, `ask`, M 8)? An alias gives its arguments.
    fn asks(&self, row: &RawItem) -> bool {
        let Ok(d) = self
            .m
            .resolve_kind(row.namespace.as_deref(), row.key(), &[Kind::Command])
        else {
            return false;
        };
        let crate::model::Source::Decl(decl) = &d.source else {
            return false;
        };
        let crate::rs::ast::ItemKind::Command { params, .. } = &decl.item.kind else {
            return false;
        };
        params.iter().any(|p| {
            matches!(
                p.source,
                Some(
                    crate::rs::ast::Source::From(_)
                        | crate::rs::ast::Source::Aim { .. }
                        | crate::rs::ast::Source::Ask(_)
                )
            )
        })
    }

    /// Checks the action at the start of a key or menu row; returns how many
    /// words it took.
    fn action(&self, row: &RawItem) -> Result<usize, String> {
        let ns = row.namespace.as_deref();
        let w = row.key();
        if w == "open" {
            let target = row.word(1).ok_or("`open` needs a menu or panel")?;
            let name = target.split('(').next().unwrap_or(target);
            self.m.resolve_kind(ns, name, &[Kind::Menu, Kind::Panel])?;
            return Ok(if row.word(2) == Some("stack") { 3 } else { 2 });
        }
        if w == "read" {
            // `read LOG`: a log to read back (D 11.4)
            let target = row.word(1).ok_or("`read` needs a log")?;
            self.m.resolve_kind(ns, target, &[Kind::Log])?;
            return Ok(2);
        }
        if w == "hold" {
            // `hold PANEL`: shown while the button is held (D 11.5)
            let target = row.word(1).ok_or("`hold` needs a panel")?;
            self.m.resolve_kind(ns, target, &[Kind::Panel])?;
            return Ok(2);
        }
        if w == "tab" {
            // `tab NAME`: the tab whose content is NAME (D 11.1)
            row.word(1).ok_or("`tab` needs a tab's content")?;
            return Ok(2);
        }
        if w == "focus" {
            // `focus MENU`: a menu docked in the layout (D 11.3)
            let target = row.word(1).ok_or("`focus` needs a docked menu")?;
            self.m.resolve_kind(ns, target, &[Kind::Menu])?;
            return Ok(2);
        }
        if names::is_vocabulary(w) {
            let dir = w
                .strip_prefix("cursor.")
                .is_some_and(|d| fields::DIRS.contains(&d));
            return if ENGINE_ACTIONS.contains(&w) || dir {
                Ok(1)
            } else {
                Err(format!("unknown engine action `{w}`"))
            };
        }
        self.m.resolve_kind(ns, w, &[Kind::Command])?;
        Ok(1)
    }

    fn menus(&mut self) {
        for def in defs_of(self.m, Kind::Menu) {
            let Some(b) = def.block() else { continue };
            if b.has_arg("list") {
                continue;
            }
            // `cursor ITEM` names the item the cursor starts on (D 11.2)
            if let Some(start) = b.arg_after("cursor")
                && !b.items.iter().any(|i| i.marker().1.key() == start)
            {
                self.r.push(b.err(format!(
                    "`cursor {start}`: the menu has no item `{start}` (D 11.2)"
                )));
            }
            for item in &b.items {
                let (_, row) = item.marker();
                let key = row.key();
                if ["TITLE", "TEXT"].contains(&key) {
                    self.r.push(item.err(format!(
                        "`{key}` is the menu's own text key and cannot be an item (D 11.2)"
                    )));
                    continue;
                }
                if !names::is_name(key) {
                    self.r.push(item.err(format!(
                        "a menu item starts with its text key NAME, not `{key}`"
                    )));
                    continue;
                }
                let rest = row.shift(1);
                let has_action =
                    !rest.tokens.is_empty() && !["hide", "disabled"].contains(&rest.key());
                if rest.key() == "adjust" {
                    continue;
                }
                // a verbs menu's items are commands (D 11.2)
                if b.has_arg("verbs") {
                    let command = if has_action { rest.key() } else { key };
                    if self
                        .m
                        .resolve_kind(
                            rest.namespace.as_deref().or(b.namespace.as_deref()),
                            command,
                            &[Kind::Command],
                        )
                        .is_err()
                    {
                        self.r.push(item.err(format!(
                            "item `{key}` of a `verbs` menu runs no command (D 11.2)"
                        )));
                    }
                    continue;
                }
                if has_action {
                    if let Err(e) = self.action(&rest) {
                        self.r.push(item.err(e));
                    }
                } else {
                    // `- RESUME` runs the command RESUME, or the engine action `resume` (D 11.2)
                    let command = self
                        .m
                        .resolve_kind(b.namespace.as_deref(), key, &[Kind::Command])
                        .is_ok();
                    if !command && !ENGINE_ACTIONS.contains(&key.to_lowercase().as_str()) {
                        self.r.push(item.err(format!("item `{key}` has no action: there is no command `{key}` and no engine action `{}`", key.to_lowercase())));
                    }
                }
            }
        }
    }

    /// Names the sound circuit's data gives (D 12): a `sounds` row's
    /// `effect` and the `room`, `ambience` and `music` of a map header and
    /// an area row (D 8.1, D 8.11). The circuit's own blocks are read and
    /// checked by the circuit itself.
    fn sound_refs(&mut self) {
        let words: [(&str, &[Kind]); 4] = [
            ("effect", &[Kind::Sfx]),
            ("room", &[Kind::Room]),
            ("ambience", &[Kind::Sfx]),
            ("music", &[Kind::Song, Kind::Sfx]),
        ];
        let mut errors = Vec::new();
        for (_, row) in self.m.section_rows("sounds") {
            let (_, row) = row.marker();
            if let Some(name) = row
                .tokens
                .iter()
                .position(|t| t.is("effect"))
                .and_then(|i| row.word(i + 1))
                && let Err(e) = self
                    .m
                    .resolve_kind(row.namespace.as_deref(), name, words[0].1)
            {
                errors.push(row.err(e));
            }
        }
        for def in defs_of(self.m, Kind::Map) {
            let Some(b) = def.block() else { continue };
            for (word, kinds) in &words[1..] {
                if let Some(name) = b.arg_after(word)
                    && let Err(e) = self.m.resolve_kind(b.namespace.as_deref(), name, kinds)
                {
                    errors.push(b.err(e));
                }
            }
            for row in b
                .subs
                .iter()
                .filter(|s| s.name == "areas")
                .flat_map(|s| &s.items)
            {
                for (word, kinds) in &words[1..] {
                    if let Some(name) = row
                        .tokens
                        .iter()
                        .position(|t| t.is(word))
                        .and_then(|i| row.word(i + 1))
                        && let Err(e) = self.m.resolve_kind(row.namespace.as_deref(), name, kinds)
                    {
                        errors.push(row.err(e));
                    }
                }
            }
        }
        // a speaker's voice and the narrator's (RLML-aanipiiri 7)
        for def in defs_of(self.m, Kind::Entity) {
            let Some(b) = def.block() else { continue };
            // a name that is not defined is told of with the fields
            for row in b.items.iter().filter(|i| i.key() == "voice") {
                if let Some(name) = row.word(1)
                    && self.m.resolve(b.namespace.as_deref(), name).is_ok()
                    && let Err(e) =
                        self.m
                            .resolve_kind(b.namespace.as_deref(), name, &[Kind::Voice])
                {
                    errors.push(row.err(e));
                }
            }
        }
        for (_, row) in self.m.section_rows("settings") {
            let (_, row) = row.marker();
            if row.key() == "narrator"
                && let Some(name) = row.word(1)
                && let Err(e) = self
                    .m
                    .resolve_kind(row.namespace.as_deref(), name, &[Kind::Voice])
            {
                errors.push(row.err(e));
            }
        }
        // a tile's own sound for a kind hides the name lookup's (D 12.7)
        for (_, row) in self.m.section_rows("tiles") {
            let (_, row) = row.marker();
            let ns = row.namespace.as_deref();
            let tile = self
                .m
                .resolve(ns, row.key())
                .map(|d| d.full.clone())
                .unwrap_or_else(|_| row.key().to_string());
            for (i, t) in row.tokens.iter().enumerate() {
                let (Some(kind), true) = (row.word(i + 1), t.is("effect")) else {
                    continue;
                };
                let Ok(kind) = self.m.resolve(ns, kind).map(|d| d.full.clone()) else {
                    continue;
                };
                for (_, s) in self.m.section_rows("sounds") {
                    let (_, s) = s.marker();
                    let sns = s.namespace.as_deref();
                    if self
                        .m
                        .resolve(sns, s.key())
                        .map(|d| d.full.as_str() == kind)
                        != Ok(true)
                    {
                        continue;
                    }
                    let Some(e) = s
                        .tokens
                        .iter()
                        .position(|t| t.is("effect"))
                        .and_then(|i| s.word(i + 1))
                    else {
                        continue;
                    };
                    let Ok(effect) = self.m.resolve(sns, e) else {
                        continue;
                    };
                    let hidden = format!("{}.{tile}", effect.full);
                    if self.m.kind(&hidden) == Some(Kind::Sfx) {
                        errors.push(row.warn(format!("`{hidden}` never plays: the tile's `effect {kind} …` comes first (D 12.7)")));
                    }
                }
            }
        }
        for e in errors {
            self.r.push(e);
        }
    }

    fn code(&mut self) {
        for d in &self.m.code {
            if d.kind != DeclKind::Handler {
                continue;
            }
            let event = d.event.as_deref().unwrap_or("");
            if names::is_vocabulary(event) {
                if !ENGINE_EVENTS.contains(&event) {
                    self.r
                        .error(&d.file, d.line, format!("unknown engine event `{event}`"));
                }
                continue;
            }
            match self
                .m
                .resolve_kind(d.namespace.as_deref(), event, &[Kind::Event])
            {
                Ok(ev) => {
                    let crate::model::Source::Decl(e) = &ev.source else {
                        continue;
                    };
                    let required = e.params.iter().filter(|p| p.default.is_none()).count();
                    if d.params.len() > e.params.len() || d.params.len() < required {
                        self.r.error(
                            &d.file,
                            d.line,
                            format!("handler of `{}` names {} parameters; the event has {} ({} without a default)", ev.full, d.params.len(), e.params.len(), required),
                        );
                    }
                }
                Err(e) => self.r.error(&d.file, d.line, e),
            }
        }
    }

    /// A root name that is also a standard library name splits the name in
    /// two (D 4.4).
    fn std_shadowing(&mut self) {
        for def in self.m.defs.values() {
            if def.full.starts_with("STD.") || def.kind == Kind::Tile {
                continue;
            }
            if let Some(std) = self.m.defs.get(&format!("STD.{}", def.full)) {
                self.r.warning(&def.file, def.line, format!("`{}` shadows the standard library's `{}` ({}); override or patch `STD.{}` instead", def.full, std.full, std.place(), def.full));
            }
        }
    }

    /// A `tiles` row for a tile that nothing uses is probably a typo (D 7.5).
    fn unused_tiles(&mut self) {
        for (_, item) in self.m.section_rows("tiles") {
            let (_, row) = item.marker();
            if row.key() == "default" {
                continue;
            }
            let Ok(full) = self.m.resolve_tile(row.namespace.as_deref(), row.key()) else {
                continue;
            };
            if !self.used_tiles.contains(&full) {
                self.r.push(item.warn(format!(
                    "tile `{}` is not used in a legend, a style or logic: a typo?",
                    row.key()
                )));
            }
        }
    }
}

/// A key as a terminal sees it: `numN` is the digit `N` (D 11.3).
fn terminal_key(k: &str) -> String {
    match k.strip_prefix("num") {
        Some(d) if d.len() == 1 && d.chars().all(|c| c.is_ascii_digit()) => d.to_string(),
        _ => k.to_string(),
    }
}

fn is_hex(s: &str) -> bool {
    s.len() == 6
        && s.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

fn is_time(s: &str) -> bool {
    let n = s.strip_suffix("ms").or_else(|| s.strip_suffix('s'));
    n.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Combining marks, joiners and variation selectors (D 8.1).
fn is_joining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F | 0x200D | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

/// `{NAME}`, `{NAME:SUFFIX}` and `{NAME.DESC}` placeholders; `{@KEY}`,
/// `{^ACTION}`, `{#TILE}` and the speech mark `{>}` are not parameters.
pub(crate) fn placeholders(text: &str) -> Vec<String> {
    braces(text)
        .into_iter()
        .filter(|p| !p.starts_with('@') && !p.starts_with('^') && !p.starts_with('#') && p != ">")
        .collect()
}

fn refs(text: &str) -> Vec<String> {
    braces(text)
        .into_iter()
        .filter_map(|p| p.strip_prefix('@').map(String::from))
        .collect()
}

fn braces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        out.push(rest[open + 1..open + close].to_string());
        rest = &rest[open + close + 1..];
    }
    out
}

fn ref_cycle(
    texts: &BTreeMap<String, &RawItem>,
    key: &str,
    path: &mut Vec<String>,
) -> Option<String> {
    let text = texts.get(key)?;
    for r in refs(text.rest(1)) {
        if r == path[0] {
            path.push(r);
            return Some(path.join(" → "));
        }
        if path.contains(&r) {
            continue;
        }
        path.push(r.clone());
        if let Some(c) = ref_cycle(texts, &r, path) {
            return Some(c);
        }
        path.pop();
    }
    None
}

/// The keyboard part of a `keys` section (D 11.3): `keyboard N` with N from
/// 2 to 8, or part 1 without it.
pub fn keyboard_part(b: &RawBlock) -> Result<u8, String> {
    if !b.has_arg("keyboard") {
        return Ok(1);
    }
    match b.arg_after("keyboard").and_then(|n| n.parse::<u8>().ok()) {
        Some(n) if (2..=8).contains(&n) => Ok(n),
        _ => Err("`keyboard N` takes a part number from 2 to 8; part 1 is the section without it (D 11.3)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert!(is_hex("5a5a6e") && !is_hex("5A5A6E") && !is_hex("#5a5a6e"));
        assert!(
            is_time("250ms")
                && is_time("1s")
                && is_time("0500ms")
                && !is_time("ms")
                && !is_time("5")
        );
        assert_eq!(
            placeholders(
                "{TARGET} ottaa {AMOUNT} {SOUND:DESC} {ITEM.DESC} {@GOLD.NAME} {^confirm}"
            ),
            ["TARGET", "AMOUNT", "SOUND:DESC", "ITEM.DESC"]
        );
        assert_eq!(refs("Löysit {@GOLD.NAME}!"), ["GOLD.NAME"]);
        assert!(is_joining('\u{0308}') && is_joining('\u{200D}') && !is_joining('a'));
    }
}
