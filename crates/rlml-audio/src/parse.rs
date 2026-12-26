//! Reads the circuit's blocks from RLML text (D 12): `sfx` with its
//! `events:`, `room`, `bus`, `duck`, `constants`, the master `volume` in
//! `settings` and the `echo` row of the `game` block.
//!
//! This reader stands in until the engine's loader (`rlml-core`) accepts
//! the sound blocks (RLML-aanipiiri, step 6): it reads only these blocks and
//! passes over all others, so a game file can be read as it is.

use crate::bank::*;
use crate::value::{self, Kind, Var};
use std::collections::HashMap;

/// A load error or warning with its line (1-based).
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// The file, as the game names it; empty for a name looked up after
    /// all files were read, and in a one-file read.
    pub file: String,
    pub line: usize,
    pub text: String,
}

/// What reading produced: the bank, the errors and the warnings.
pub struct Read {
    pub bank: Bank,
    pub errors: Vec<Note>,
    pub warnings: Vec<Note>,
}

enum Block {
    None,
    Sfx(Sfx),
    /// An effect after a blank line: an `events:` sub-block may still follow.
    Pending(Sfx),
    /// An effect's `events:` sub-block, which outlives blank lines (D 2.2).
    Events(Sfx),
    Constants,
    Settings,
    /// A `curve` and the rows of its drawing so far.
    Curve(Curve, Vec<String>),
    /// A `wave`'s name and the rows of its drawing so far.
    Wave(String, Vec<String>),
    /// The `game` block: only its `echo` row is the circuit's.
    Game,
    /// A `midi` song and the settings its items add.
    Midi(Box<MidiDef>),
    Suite(Box<SuiteDef>),
    /// An `instrument` and its settings so far.
    Instrument(Box<InstrumentDef>),
    /// A block this reader does not know, or a sub-block it skips.
    Other,
}

/// The name midisidious gives the `midi` block's items in its errors.
const ITEMS: &str = "<items>";

/// A `midi` header as read, until its items end.
#[derive(Debug)]
struct MidiDef {
    song: Song,
    path: std::path::PathBuf,
    file: String,
    line: usize,
    loop_from: Option<u32>,
    bank: Option<String>,
    sections: Vec<Section>,
    /// Told by `preload`: the singing is rendered at once.
    preload: bool,
    sing: Vec<Sing>,
    layers: Vec<LayerDef>,
    vary: Vec<VaryDef>,
    /// `- fit SONG`
    fit: Option<FitDef>,
    /// `sing from "FILE"`: the words and melodies are another file's.
    sing_from: Option<std::path::PathBuf>,
}

/// `- layer "TRACK" from P%` (D 12.12).
#[derive(Debug)]
struct LayerDef {
    track: String,
    from: u8,
    file: String,
    line: usize,
}

/// `- vary "TRACK"|all WHAT A..B` (D 12.12).
#[derive(Debug)]
struct VaryDef {
    /// `None` is all of them.
    track: Option<String>,
    what: Varied,
    ends: [f32; 2],
    q: Option<f32>,
    file: String,
    line: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Varied {
    Expression,
    Reverb,
    Detune,
    Low,
}

/// `- fit SONG [except "TRACK"…]` (D 12.12)
#[derive(Debug)]
struct FitDef {
    song: String,
    except: Vec<String>,
    scope: Scope,
}

/// A `suite` as read, until its items end (D 12.12).
#[derive(Debug)]
struct SuiteDef {
    /// The name, bus, gain, bank and settings, as of a `midi`.
    midi: MidiDef,
    parts: Vec<PartDef>,
    moves: Vec<MoveDef>,
}

#[derive(Debug)]
struct PartDef {
    name: String,
    files: Vec<std::path::PathBuf>,
    looped: bool,
    then: Option<String>,
    line: usize,
}

#[derive(Debug)]
struct MoveDef {
    from: String,
    to: String,
    via: Option<String>,
    fill: Option<String>,
    at: Option<crate::suite::At>,
    line: usize,
}

/// `- sing ["TRACK"] [VOICE] [gain P%] [pan P%] [with melody]` as read.
#[derive(Debug)]
struct Sing {
    /// The singer it is about; `None` is all of them.
    track: Option<String>,
    voice: Option<String>,
    gain: f32,
    pan: Option<f32>,
    melody: bool,
    scope: Scope,
}

/// A song whose singers wait for their voices' definitions.
struct SingRef {
    song: usize,
    singers: Vec<kuiskaaja::Singer>,
    /// At least one.
    sing: Vec<Sing>,
    preload: bool,
}

/// An `instrument` header as read, until its items end.
#[derive(Debug)]
struct InstrumentDef {
    name: String,
    program: Option<u8>,
    bank: Option<String>,
    /// `drums`, and its kit if one is named.
    drums: Option<Option<String>>,
    keys: Vec<(String, String)>,
    file: String,
    line: usize,
}

/// A section of a song's settings, its line and its `KEY VALUE` pairs.
type Section = (String, usize, Vec<(String, String)>);

/// Where a name was written: its namespace, file and line, for looking it
/// up and telling of it once every file is read.
#[derive(Clone, Debug, Default)]
struct Scope {
    ns: Option<String>,
    file: String,
    line: usize,
}

struct Reader {
    bank: Bank,
    errors: Vec<Note>,
    warnings: Vec<Note>,
    constants: HashMap<String, String>,
    namespace: Option<String>,
    block: Block,
    line: usize,
    /// Effects whose `events:` names are looked up once all is read, with
    /// the namespace they were written in.
    resolve: Vec<(usize, Scope)>,
    /// The namespace each `duck` rule was written in.
    duck_ns: Vec<Scope>,
    /// The curves layers name, with the namespace they were written in.
    curve_refs: Vec<(String, Scope)>,
    /// The waves and `audio` sounds layers name, the same way.
    wave_refs: Vec<(String, Scope)>,
    sample_refs: Vec<(String, Scope)>,
    sing_refs: Vec<SingRef>,
    /// The songs with `- fit SONG`, and the name.
    fit_refs: Vec<(usize, FitDef)>,
    /// Where each of [`Bank::notes`] was written.
    note_refs: Vec<Scope>,
    /// The file's folder (the game's root for a path from `/`) and the
    /// `workdir` set in it.
    dir: std::path::PathBuf,
    workdir: Option<String>,
    /// The game's root, where a path from `/` starts, and the file being
    /// read.
    root: std::path::PathBuf,
    file: String,
    /// Where the sound files come from, if not the disk.
    blobs: Option<Blobs>,
}

/// Reads RLML text; a `.md` file's text is read from its code blocks.
/// `audio` paths are relative to the working folder.
pub fn read(src: &str, markdown: bool) -> Read {
    read_in(src, markdown, None)
}

fn read_in(src: &str, markdown: bool, dir: Option<std::path::PathBuf>) -> Read {
    let dir = dir.unwrap_or_default();
    let mut r = Reader::new(dir.clone());
    r.dir = dir;
    r.text(src, markdown);
    r.done()
}

/// One of a game's files for [`read_game`].
pub struct GameFile {
    /// The name diagnostics show.
    pub name: String,
    pub src: String,
    /// The file's folder, where its relative paths start.
    pub dir: std::path::PathBuf,
    pub markdown: bool,
}

/// Reads a game's files in load order as one bank (D 12): `constants` are
/// shared, and namespaces, `workdir` and blocks end with their file. A
/// path from `/` starts at `root`.
pub fn read_game(files: &[GameFile], root: &std::path::Path) -> Read {
    read_game_from(files, root, None)
}

/// Reads a file's bytes by its path: the browser's game holds its sound
/// files in memory, not on a disk.
pub type Blobs = Box<dyn Fn(&std::path::Path) -> Result<Vec<u8>, String>>;

/// As [`read_game`], with the sound files (MIDI, `.mid.cfg`, samples)
/// read through `blobs` when it is given. A `stream` is then decoded
/// whole, as there is no thread to decode it while it plays.
pub fn read_game_from(files: &[GameFile], root: &std::path::Path, blobs: Option<Blobs>) -> Read {
    let mut r = Reader::new(root.to_path_buf());
    r.blobs = blobs;
    for f in files {
        r.file = f.name.clone();
        r.dir = f.dir.clone();
        r.namespace = None;
        r.workdir = None;
        r.text(&f.src, f.markdown);
    }
    r.file.clear();
    r.done()
}

fn words_of(v: Varied) -> &'static str {
    match v {
        Varied::Expression => "expression",
        Varied::Reverb => "reverb",
        Varied::Detune => "detune",
        Varied::Low => "low",
    }
}

impl Reader {
    fn new(root: std::path::PathBuf) -> Reader {
        Reader {
            root,
            file: String::new(),
            dir: std::path::PathBuf::new(),
            workdir: None,
            wave_refs: vec![],
            sample_refs: vec![],
            note_refs: vec![],
            sing_refs: vec![],
            fit_refs: vec![],
            bank: Bank::default(),
            errors: vec![],
            warnings: vec![],
            constants: HashMap::new(),
            namespace: None,
            block: Block::None,
            line: 0,
            resolve: vec![],
            duck_ns: vec![],
            curve_refs: vec![],
            blobs: None,
        }
    }

    /// A sound file's bytes: from `blobs`, or else the disk.
    fn bytes(&self, path: &std::path::Path) -> Result<Vec<u8>, String> {
        match &self.blobs {
            Some(b) => b(path),
            None => std::fs::read(path).map_err(|e| e.to_string()),
        }
    }

    /// Reads one file's text into the bank.
    fn text(&mut self, src: &str, markdown: bool) {
        let r = self;
        let mut fenced = false;
        // a RogueScript block is not the circuit's (RS 2.1)
        let mut code = false;
        for (n, raw) in src.lines().enumerate() {
            r.line = n + 1;
            let t = raw.trim();
            if t.starts_with("```") {
                fenced = !fenced;
                code = fenced && t.trim_start_matches('`').trim() == "roguescript";
                // a fence ends a block, as a blank line does
                r.soft_end();
                continue;
            }
            if (markdown && !fenced) || code {
                continue;
            }
            if t.is_empty() {
                r.soft_end();
                continue;
            }
            // a drawing keeps its leading spaces
            if let Block::Curve(_, rows) | Block::Wave(_, rows) = &mut r.block
                && t.chars().all(|c| c == '#' || c == ' ')
            {
                rows.push(raw.trim_end().to_string());
                continue;
            }
            if t == ">" || t.starts_with("> ") {
                continue;
            }
            r.row(strip_comment(t));
        }
        r.end();
    }

    /// Looks up the names once every file is read.
    fn done(mut self) -> Read {
        let r = &mut self;
        r.resolve_events();
        r.resolve_ducks();
        r.resolve_fits();
        r.resolve_curves();
        r.resolve_sources();
        r.resolve_notes();
        r.resolve_singing();
        Read {
            bank: self.bank,
            errors: self.errors,
            warnings: self.warnings,
        }
    }
}

/// `"TEXT" REST`: the text between the quotes and what follows them.
fn quoted(t: &str) -> Option<(&str, &str)> {
    let t = t.strip_prefix('"')?;
    let end = t.find('"')?;
    Some((&t[..end], t[end + 1..].trim_start()))
}

/// A word of an item, and whether it was in quotes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Word<'a> {
    Plain(&'a str),
    Quoted(&'a str),
}

/// Splits an item at spaces, keeping `"TWO WORDS"` as one; `None` if a
/// quote is left open.
fn words(mut t: &str) -> Option<Vec<Word<'_>>> {
    let mut out = vec![];
    loop {
        t = t.trim_start();
        if t.is_empty() {
            return Some(out);
        }
        if t.starts_with('"') {
            let (w, rest) = quoted(t)?;
            out.push(Word::Quoted(w));
            t = rest;
        } else {
            let end = t.find(char::is_whitespace).unwrap_or(t.len());
            out.push(Word::Plain(&t[..end]));
            t = &t[end..];
        }
    }
}

/// The two ends of an instrument: `with` over the recipe's own settings,
/// and a range (`release 0.3..0.6`) its low value in the first and its high
/// one in the second.
fn cook(
    r: &Recipe,
    with: &[(String, String)],
    line: usize,
) -> Result<(midisidious::Instrument, midisidious::Instrument), String> {
    let mut lo = vec![];
    let mut hi = vec![];
    for (k, v) in r.keys.iter().chain(with) {
        let (a, b) = v.split_once("..").unwrap_or((v, v));
        if v.contains("..") && (a.parse::<f64>().is_err() || b.parse::<f64>().is_err()) {
            return Err(format!("{k} = {v}: a range is two numbers (`0.3..0.6`)"));
        }
        lo.push((k.clone(), a.to_string()));
        hi.push((k.clone(), b.to_string()));
    }
    let banks = midisidious::Banks::builtin();
    let make = |keys: &[(String, String)]| {
        midisidious::instrument(
            r.program,
            r.drums,
            r.bank.as_deref(),
            keys,
            &banks,
            ITEMS,
            line,
        )
    };
    let from = make(&lo)?;
    let to = if lo == hi { from } else { make(&hi)? };
    Ok((from, to))
}

/// A layer of `source` with every field at its default.
fn plain_layer(source: Source) -> Layer {
    let pc = |v: f32| Var::fixed(Kind::Percent, v);
    Layer {
        source,
        pitch: Pitch::None,
        tune: Var::fixed(Kind::Semis, 0.0),
        width: pc(0.5),
        glide: None,
        vibrato: None,
        step_loop: None,
        pwm: None,
        fm: None,
        ring: false,
        sync: false,
        drive: pc(0.0),
        filter: None,
        env: Env::Hold,
        gain: pc(1.0),
        pan: pc(0.0),
        delay: Var::fixed(Kind::Time, 0.0),
        reverb: pc(0.0),
        lfo_gain: None,
        lfo_cutoff: None,
    }
}

/// Reads a file: `.md` from its code blocks. `audio` paths are relative to
/// its folder, and a path from `/` to that folder too (the game's root).
pub fn read_file(path: &std::path::Path) -> Result<Read, String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let markdown = path.extension().is_some_and(|e| e == "md");
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    Ok(read_in(&src, markdown, Some(dir)))
}

/// Drops a trailing `**…**` comment (D 2.5).
fn strip_comment(t: &str) -> &str {
    for m in ["***", "**", "~~"] {
        if t.ends_with(m)
            && let Some(i) = t[..t.len() - m.len()].rfind(m)
            && (i == 0 || t.as_bytes()[i - 1] == b' ')
        {
            return t[..i].trim_end();
        }
    }
    t
}

impl Reader {
    fn err(&mut self, text: impl Into<String>) {
        self.errors.push(Note {
            file: self.file.clone(),
            line: self.line,
            text: text.into(),
        });
    }

    fn warn(&mut self, text: impl Into<String>) {
        self.warnings.push(Note {
            file: self.file.clone(),
            line: self.line,
            text: text.into(),
        });
    }

    /// A blank line or a fence: it ends a block, but not a sub-block, and
    /// an effect's `events:` may still follow it.
    fn soft_end(&mut self) {
        self.block = match std::mem::replace(&mut self.block, Block::None) {
            Block::Sfx(s) | Block::Pending(s) => Block::Pending(s),
            Block::Events(s) => Block::Events(s),
            Block::Curve(c, rows) => {
                self.finish_curve(c, rows);
                Block::None
            }
            Block::Wave(n, rows) => {
                self.finish_wave(n, rows);
                Block::None
            }
            Block::Midi(m) => {
                self.finish_midi(*m);
                Block::None
            }
            Block::Suite(d) => {
                self.finish_suite(*d);
                Block::None
            }
            Block::Instrument(d) => {
                self.finish_instrument(*d);
                Block::None
            }
            _ => Block::None,
        };
    }

    /// A new header or the end of the text.
    fn end(&mut self) {
        match std::mem::replace(&mut self.block, Block::None) {
            Block::Sfx(s) | Block::Pending(s) | Block::Events(s) => self.finish(s),
            Block::Curve(c, rows) => self.finish_curve(c, rows),
            Block::Wave(n, rows) => self.finish_wave(n, rows),
            Block::Midi(m) => self.finish_midi(*m),
            Block::Suite(d) => self.finish_suite(*d),
            Block::Instrument(d) => self.finish_instrument(*d),
            _ => {}
        }
    }

    /// A drawing's columns: each the height of its top `#`, the bottom row
    /// 0 % and the top 100 % (D 12.6).
    fn finish_curve(&mut self, mut c: Curve, rows: Vec<String>) {
        let name = c.name.clone();
        if rows.len() < 2 {
            self.err(format!("`curve {name}` needs a drawing of at least 2 rows"));
            return;
        }
        let grid: Vec<Vec<bool>> = rows
            .iter()
            .map(|r| r.chars().map(|ch| ch == '#').collect())
            .collect();
        let width = grid.iter().map(Vec::len).max().unwrap_or(0);
        if !(2..=MAX_COLUMNS).contains(&width) {
            self.err(format!(
                "`curve {name}` has {width} columns; 2..{MAX_COLUMNS}"
            ));
            return;
        }
        let h = grid.len();
        let cell = |row: usize, col: usize| grid[row].get(col).copied().unwrap_or(false);
        for col in 0..width {
            let top = (0..h).find(|&row| cell(row, col));
            let value = match top {
                None => 0.0,
                Some(top) => {
                    if let Some(row) = (top..h).find(|&row| !cell(row, col)) {
                        self.err(format!(
                            "`curve {name}`: column {} has a gap in row {}",
                            col + 1,
                            row + 1
                        ));
                        return;
                    }
                    (h - 1 - top) as f32 / (h - 1) as f32
                }
            };
            c.points.push(value);
        }
        self.bank.add_curve(c);
    }

    /// One cycle: each column is the height of its top `#`, the middle of
    /// the drawing zero, the top row 1 and the bottom −1 (D 12.6).
    fn finish_wave(&mut self, name: String, rows: Vec<String>) {
        if rows.len() < 2 {
            self.err(format!("`wave {name}` needs a drawing of at least 2 rows"));
            return;
        }
        let grid: Vec<Vec<bool>> = rows
            .iter()
            .map(|r| r.chars().map(|ch| ch == '#').collect())
            .collect();
        let width = grid.iter().map(Vec::len).max().unwrap_or(0);
        if !(2..=MAX_COLUMNS).contains(&width) {
            self.err(format!(
                "`wave {name}` has {width} columns; 2..{MAX_COLUMNS}"
            ));
            return;
        }
        let h = grid.len();
        let mid = (h - 1) as f32 / 2.0;
        let cell = |row: usize, col: usize| grid[row].get(col).copied().unwrap_or(false);
        let mut cols = Vec::with_capacity(width);
        for col in 0..width {
            let rows: Vec<usize> = (0..h).filter(|&r| cell(r, col)).collect();
            // a column's marks touch: a steep edge is drawn as a line
            if rows.windows(2).any(|w| w[1] != w[0] + 1) {
                self.err(format!("`wave {name}`: column {} has a gap", col + 1));
                return;
            }
            cols.push(rows.first().map_or(0.0, |&top| (mid - top as f32) / mid));
        }
        self.bank.waves.retain(|w| w.name != name);
        self.bank.waves.push(crate::wave::Wave::new(name, &cols));
    }

    /// A wave or sound that a layer names: an index into `refs` until all
    /// is read.
    fn refer(refs: &mut Vec<(String, Scope)>, name: &str, scope: Scope) -> usize {
        refs.push((name.to_string(), scope));
        refs.len() - 1
    }

    /// Looks up the waves and sounds that layers name.
    fn resolve_sources(&mut self) {
        let look = |refs: &[(String, Scope)], names: &[String]| -> Vec<Option<usize>> {
            refs.iter()
                .map(|(name, sc)| {
                    let find = |n: &str| names.iter().position(|x| x == n);
                    sc.ns
                        .as_ref()
                        .and_then(|ns| find(&format!("{ns}.{name}")))
                        .or_else(|| find(name))
                })
                .collect()
        };
        let wave_names: Vec<String> = self.bank.waves.iter().map(|w| w.name.clone()).collect();
        let sample_names: Vec<String> = self.bank.samples.iter().map(|s| s.name.clone()).collect();
        let waves = look(&self.wave_refs, &wave_names);
        let samples = look(&self.sample_refs, &sample_names);
        for (k, (name, sc)) in self.wave_refs.iter().enumerate() {
            if waves[k].is_none() {
                self.errors.push(Note {
                    file: sc.file.clone(),
                    line: sc.line,
                    text: format!("no wave `{name}`"),
                });
            }
        }
        for (k, (name, sc)) in self.sample_refs.iter().enumerate() {
            if samples[k].is_none() {
                self.errors.push(Note {
                    file: sc.file.clone(),
                    line: sc.line,
                    text: format!("no `audio` sound `{name}` for `sample`"),
                });
            }
        }
        for s in &mut self.bank.sfx {
            for l in &mut s.layers {
                l.source = match l.source {
                    // an `audio` sound's own layer already holds its index
                    Source::Wave(k) if k < waves.len() => {
                        Source::Wave(waves[k].unwrap_or(usize::MAX))
                    }
                    Source::Sample(k) if k >= 1 << 30 => Source::Sample(k - (1 << 30)),
                    Source::Sample(k) if k < samples.len() => {
                        Source::Sample(samples[k].unwrap_or(usize::MAX))
                    }
                    other => other,
                };
            }
        }
    }

    /// `workdir "/audio"`: later paths of this file are in it (D 12.1).
    fn set_workdir(&mut self, t: &str) {
        match quoted(t.strip_prefix("workdir").unwrap_or("").trim_start()) {
            Some((w, "")) => self.workdir = Some(w.to_string()),
            _ => self.err("`workdir` is `workdir \"FOLDER\"`"),
        }
    }

    fn path(&self, p: &str) -> std::path::PathBuf {
        let from_root = |p: &str| self.root.join(p.trim_start_matches('/'));
        if p.starts_with('/') {
            return from_root(p);
        }
        match &self.workdir {
            Some(w) if w.starts_with('/') => from_root(w).join(p),
            Some(w) => self.dir.join(w).join(p),
            None => self.dir.join(p),
        }
    }

    /// `[preload] audio "FILE" as NAME [stream] [loop [from T [to T]]]
    /// [bus N] [gain P%]` (D 12.1). The sound is also an effect of that
    /// name, which plays it.
    fn audio(&mut self, t: &str) {
        let t = t.strip_prefix("preload").unwrap_or(t).trim_start();
        let Some((file, rest)) = quoted(t.strip_prefix("audio").unwrap_or("").trim_start()) else {
            self.err("`audio` is `audio \"FILE\" as NAME`");
            return;
        };
        let toks: Vec<&str> = rest.split_whitespace().collect();
        let (Some(&"as"), Some(name)) = (toks.first(), toks.get(1)) else {
            self.err(format!("`audio \"{file}\"` needs `as NAME`"));
            return;
        };
        let name = self.full(name);
        let mut sfx = Sfx {
            name: name.clone(),
            bus: 0,
            gain: Var::fixed(Kind::Percent, 1.0),
            max: None,
            gap: 0.0,
            priority: 5,
            length: None,
            pitch: Var::fixed(Kind::Semis, 0.0),
            looped: false,
            layers: vec![],
            events: vec![],
        };
        let (mut stream, mut from, mut to) = (false, 0.0f32, None);
        let mut i = 2;
        while i < toks.len() {
            let arg = toks.get(i + 1).copied().unwrap_or("");
            let time = |r: &mut Reader| -> Option<f32> {
                let v = r.get(arg, &[Kind::Time])?;
                if v.is_range() {
                    r.err("`audio`: a loop's times are not ranges");
                    return None;
                }
                Some(v.lo)
            };
            match toks[i] {
                "stream" => stream = true,
                "loop" => sfx.looped = true,
                "from" if sfx.looped => {
                    let Some(v) = time(self) else { return };
                    from = v;
                    i += 1;
                }
                "to" if sfx.looped => {
                    let Some(v) = time(self) else { return };
                    to = Some(v);
                    i += 1;
                }
                "bus" => {
                    let Some(b) = self.get_bus(arg) else { return };
                    sfx.bus = b;
                    i += 1;
                }
                "gain" => {
                    let Some(g) = self.get(arg, &[Kind::Percent]) else {
                        return;
                    };
                    sfx.gain = g;
                    i += 1;
                }
                f => {
                    self.err(format!("`audio … as {name}`: unknown field `{f}`"));
                    return;
                }
            }
            i += 1;
        }
        let path = self.path(file);
        let loaded = if self.blobs.is_some() {
            self.bytes(&path)
                .and_then(crate::sample::load_bytes)
                .map(|p| {
                    let s = p.seconds();
                    (std::sync::Arc::new(p), Some(s))
                })
        } else if stream {
            crate::sample::stream(&path)
        } else {
            crate::sample::load(&path).map(|p| {
                let s = p.seconds();
                (std::sync::Arc::new(p), Some(s))
            })
        };
        let (pcm, seconds) = match loaded {
            Ok(x) => x,
            Err(e) => {
                self.err(format!("`audio \"{file}\"` ({}): {e}", path.display()));
                return;
            }
        };
        if let Some(s) = seconds {
            if stream && s < crate::sample::SHORT_STREAM {
                self.warn(format!(
                    "`{name}` is {s:.1} s: a short sound as a `stream` may start late"
                ));
            }
            if to.is_some_and(|to| to > s + 0.001) || from >= to.unwrap_or(s) {
                self.err(format!(
                    "`{name}`: the loop must be inside the sound ({s:.3} s) and `from` before `to`"
                ));
                return;
            }
        }
        let sample = Sample {
            name: name.clone(),
            pcm,
            stream,
            looped: sfx.looped,
            loop_from: from,
            loop_to: to,
        };
        // a later declaration of the same name replaces it (D 4.5)
        let k = match self.bank.samples.iter().position(|s| s.name == name) {
            Some(k) => {
                self.bank.samples[k] = sample;
                k
            }
            None => {
                self.bank.samples.push(sample);
                self.bank.samples.len() - 1
            }
        };
        // the sound's own layer: marked as already resolved
        sfx.layers.push(plain_layer(Source::Sample(k + (1 << 30))));
        self.bank.add(sfx);
    }

    /// `midi "FILE" as NAME [loop [from T]] [bus N] [gain P%] [bank B]`
    /// (D 12.1): midisidious plays the song with the settings of the
    /// `FILE.cfg` (`theme.mid.cfg`) beside it, and the block's items go over them.
    fn midi(&mut self, t: &str) -> Block {
        let Some((file, rest)) = quoted(t.strip_prefix("midi").unwrap_or("").trim_start()) else {
            self.err("`midi` is `midi \"FILE\" as NAME`");
            return Block::Other;
        };
        let toks: Vec<&str> = rest.split_whitespace().collect();
        let (Some(&"as"), Some(name)) = (toks.first(), toks.get(1)) else {
            self.err(format!("`midi \"{file}\"` needs `as NAME`"));
            return Block::Other;
        };
        let name = self.full(name);
        let mut m = self.midi_def(&name, self.path(file));
        let what = format!("midi … as {name}");
        if !self.song_fields(&mut m, &what, &toks[2..], true) {
            return Block::Other;
        }
        Block::Midi(Box::new(m))
    }

    fn midi_def(&self, name: &str, path: std::path::PathBuf) -> MidiDef {
        MidiDef {
            song: Song {
                name: name.to_string(),
                song: Default::default(),
                bus: 0,
                gain: 1.0,
                looped: false,
                loop_from: 0,
                singing: None,
                layers: Default::default(),
                phrase: crate::layers::PHRASE,
                fit: None,
                part: None,
            },
            path,
            file: self.file.clone(),
            line: self.line,
            loop_from: None,
            bank: None,
            sections: vec![],
            preload: false,
            sing: vec![],
            layers: vec![],
            vary: vec![],
            fit: None,
            sing_from: None,
        }
    }

    /// The fields of a `midi` or `suite` header after its name.
    fn song_fields(&mut self, m: &mut MidiDef, what: &str, toks: &[&str], loops: bool) -> bool {
        let mut i = 0;
        while i < toks.len() {
            let arg = toks.get(i + 1).copied().unwrap_or("");
            match toks[i] {
                "loop" if loops => m.song.looped = true,
                "from" if m.song.looped => {
                    let Some(v) = self.get(arg, &[Kind::Time]) else {
                        return false;
                    };
                    if v.is_range() {
                        self.err(format!("`{what}`: a loop's time is not a range"));
                        return false;
                    }
                    m.loop_from = Some((v.lo * 1000.0).round() as u32);
                    i += 1;
                }
                "bus" => {
                    let Some(b) = self.get_bus(arg) else {
                        return false;
                    };
                    m.song.bus = b;
                    i += 1;
                }
                "gain" => {
                    let Some(g) = self.get(arg, &[Kind::Percent]) else {
                        return false;
                    };
                    if g.is_range() {
                        self.err(format!("`{what}`: its gain is not a range"));
                        return false;
                    }
                    m.song.gain = g.lo;
                    i += 1;
                }
                "bank" if !arg.is_empty() => {
                    m.bank = Some(arg.to_string());
                    i += 1;
                }
                f => {
                    self.err(format!("`{what}`: unknown field `{f}`"));
                    return false;
                }
            }
            i += 1;
        }
        true
    }

    /// `- SECTION KEY VALUE …`: the section as in `.mid.cfg` (`song`,
    /// `default`, a channel `3`, `program 49` or `3 program 49`), then its
    /// settings.
    fn midi_item(&mut self, m: &mut MidiDef, item: &str, toks: &[&str]) {
        let num = |t: Option<&&str>| t.is_some_and(|t| t.parse::<u32>().is_ok());
        let n = match toks.first() {
            Some(&"sing") => {
                self.sing_item(m, item.trim_start().trim_start_matches("sing"));
                return;
            }
            Some(&"layer") => {
                self.layer_item(m, item);
                return;
            }
            Some(&"vary") => {
                self.vary_item(m, item);
                return;
            }
            // `- fit SONG` (D 12.12)
            Some(&"fit") => {
                let words = words(item.trim_start().trim_start_matches("fit"));
                let words = words.unwrap_or_default();
                let names = |w: &[Word]| -> Option<Vec<String>> {
                    (w.iter())
                        .map(|w| match w {
                            Word::Quoted(t) => Some(t.trim().to_string()),
                            Word::Plain(_) => None,
                        })
                        .collect()
                };
                let except = match &words[..] {
                    [Word::Plain(_)] => Some(vec![]),
                    [Word::Plain(_), Word::Plain("except"), rest @ ..] if !rest.is_empty() => {
                        names(rest)
                    }
                    _ => None,
                };
                match (words.first(), except) {
                    (Some(Word::Plain(song)), Some(except)) if m.fit.is_none() => {
                        m.fit = Some(FitDef {
                            song: song.to_string(),
                            except,
                            scope: self.scope(),
                        });
                    }
                    _ => self.err(format!(
                        "`{}`: it is `fit SONG [except \"TRACK\"…]`, once",
                        m.song.name
                    )),
                }
                return;
            }
            // `- phrase N` (D 12.12)
            Some(&"phrase") => {
                let n = toks.get(1).and_then(|n| n.parse::<u8>().ok());
                match n.filter(|n| toks.len() == 2 && (1..=64).contains(n)) {
                    Some(n) => m.song.phrase = n,
                    None => self.err(format!(
                        "`{}`: a phrase is `phrase N`, 1 to 64 bars",
                        m.song.name
                    )),
                }
                return;
            }
            Some(&"song") | Some(&"default") => 1,
            Some(&"program") if num(toks.get(1)) => 2,
            Some(_) if num(toks.first()) && toks.get(1) == Some(&"program") => 3,
            Some(_) if num(toks.first()) => 1,
            _ => {
                self.err(format!(
                    "`{}`: an item starts with `sing`, `layer`, `vary`, `phrase`, `fit`, `song`, `default`, a channel or `program P`",
                    m.song.name
                ));
                return;
            }
        };
        let rest = &toks[n.min(toks.len())..];
        if rest.is_empty() || !rest.len().is_multiple_of(2) {
            self.err(format!(
                "`{}`: the settings are `KEY VALUE` pairs",
                m.song.name
            ));
            return;
        }
        let sec = match toks[0] {
            "default" => "DEFAULT".to_string(),
            _ => toks[..n].join(" "),
        };
        let kv = rest
            .chunks(2)
            .map(|p| (p[0].to_string(), p[1].to_string()))
            .collect();
        m.sections.push((sec, self.line, kv));
    }

    /// `- layer "TRACK" from P%` (D 12.12): the track is heard from that
    /// tension on.
    fn layer_item(&mut self, m: &mut MidiDef, item: &str) {
        let name = &m.song.name;
        let words = words(item.trim_start().trim_start_matches("layer"));
        let (track, from) = match words.as_deref() {
            Some([Word::Quoted(t), Word::Plain("from"), Word::Plain(p)]) => (t.trim(), *p),
            _ => {
                self.err(format!("`{name}`: a layer is `layer \"TRACK\" from P%`"));
                return;
            }
        };
        let limit = from.strip_suffix('%').and_then(|p| p.parse::<u8>().ok());
        let Some(limit) = limit.filter(|p| (1..=100).contains(p)) else {
            self.err(format!(
                "`{name}`: `layer \"{track}\" from {from}`: it is 1% to 100%"
            ));
            return;
        };
        if m.layers.iter().any(|l| l.track == track) {
            self.err(format!("`{name}`: `layer \"{track}\"` is there already"));
            return;
        }
        m.layers.push(LayerDef {
            track: track.to_string(),
            from: limit,
            file: self.file.clone(),
            line: self.line,
        });
    }

    /// `- vary "TRACK"|all expression|reverb|detune A..B` or `- vary all low
    /// A..B [q N]` (D 12.12): the values at the tensions 0 and 100.
    fn vary_item(&mut self, m: &mut MidiDef, item: &str) {
        let name = m.song.name.clone();
        let usage =
            "it is `vary \"TRACK\"|all expression|reverb|detune A..B` or `vary all low A..B [q N]`";
        let words = words(item.trim_start().trim_start_matches("vary"));
        let words = words.unwrap_or_default();
        let track = match words.first() {
            Some(Word::Quoted(t)) => Some(t.trim().to_string()),
            Some(Word::Plain("all")) => None,
            _ => {
                self.err(format!("`{name}`: {usage}"));
                return;
            }
        };
        let (what, range, q) = match words[1..] {
            [Word::Plain(w), Word::Plain(r)] => (w, r, None),
            [
                Word::Plain("low"),
                Word::Plain(r),
                Word::Plain("q"),
                Word::Plain(q),
            ] => ("low", r, Some(q)),
            _ => {
                self.err(format!("`{name}`: {usage}"));
                return;
            }
        };
        let (what, kind, ends, scale) = match what {
            "expression" => (Varied::Expression, Kind::Percent, [0.0, 1.0], "0% to 100%"),
            "reverb" => (Varied::Reverb, Kind::Percent, [0.0, 1.0], "0% to 100%"),
            "detune" => (
                Varied::Detune,
                Kind::Cents,
                [-100.0, 100.0],
                "-100c to 100c",
            ),
            "low" => (Varied::Low, Kind::Freq, [20.0, 20_000.0], "20hz to 20khz"),
            _ => {
                self.err(format!("`{name}`: `vary … {what}`: {usage}"));
                return;
            }
        };
        let Some(v) = self.get(range, &[kind]) else {
            return;
        };
        let wrong = if !(ends[0]..=ends[1]).contains(&v.lo) || !(ends[0]..=ends[1]).contains(&v.hi)
        {
            Some(format!("`{what:?} {range}`: it is {scale}").to_lowercase())
        } else if what == Varied::Detune && track.is_none() {
            Some("`vary all detune` would only move the song's pitch: name a track".into())
        } else if what == Varied::Low && track.is_some() {
            Some("the filter is over the whole song: `vary all low A..B`".into())
        } else if (m.vary.iter()).any(|d| d.track == track && d.what == what) {
            Some(format!("this `vary … {}` is there already", words_of(what)))
        } else {
            None
        };
        if let Some(w) = wrong {
            self.err(format!("`{name}`: {w}"));
            return;
        }
        let q = match q {
            None => None,
            Some(t) => match self.get(t, &[Kind::Ratio, Kind::Int]) {
                Some(v) if (0.5..=10.0).contains(&v.lo) && !v.is_range() => Some(v.lo),
                Some(_) => {
                    self.err(format!("`{name}`: `q {t}`: it is 0.5 to 10"));
                    return;
                }
                None => return,
            },
        };
        m.vary.push(VaryDef {
            track,
            what,
            ends: [v.lo, v.hi],
            q,
            file: self.file.clone(),
            line: self.line,
        });
    }

    /// What the tension does to each file: the layers and `vary`, where a
    /// track's own row wins over `all`.
    fn file_layers(
        &mut self,
        name: &str,
        midi: (&[LayerDef], &[VaryDef]),
        files: &[&midisidious::Song],
    ) -> Vec<crate::layers::Layers> {
        use crate::layers::{Layers, Low};
        let (layers, vary) = midi;
        let from = self.file_limits(name, layers, vary, files);
        let mut out = vec![];
        for (f, from) in files.iter().zip(from) {
            let mut l = Layers {
                from,
                ..Layers::default()
            };
            // the tracks whose row a channel has, by what it varies
            let mut by: Vec<(usize, &VaryDef)> = vec![];
            let all = vary.iter().filter(|d| d.track.is_none());
            for d in all.chain(vary.iter().filter(|d| d.track.is_some())) {
                if d.what == Varied::Low {
                    l.low = Some(Low::new(d.ends, d.q, f.bank.as_deref()));
                    continue;
                }
                let mine = |t: &&midisidious::Track| d.track.as_ref().is_none_or(|n| t.name == *n);
                let channels = f.tracks.iter().filter(mine).fold(0, |a, t| a | t.channels);
                for ch in (0..16).filter(|c| channels >> c & 1 != 0) {
                    let v = &mut l.vary[ch];
                    match d.what {
                        Varied::Expression => v.expression = d.ends,
                        Varied::Reverb => v.reverb = d.ends,
                        Varied::Detune => v.cents = d.ends,
                        Varied::Low => {}
                    }
                    let other = by.iter().find(|(c, o)| {
                        *c == ch && o.what == d.what && o.track.is_some() && o.ends != d.ends
                    });
                    if let (Some((_, o)), Some(b)) = (other, &d.track) {
                        let a = o.track.clone().unwrap_or_default();
                        self.errors.push(Note {
                            file: d.file.clone(),
                            line: d.line,
                            text: format!(
                                "`{name}`: \"{a}\" and \"{b}\" share channel {} in {}: it varies one way",
                                ch + 1,
                                f.name
                            ),
                        });
                    }
                    by.push((ch, d));
                }
            }
            out.push(l);
        }
        out
    }

    /// The layers of each file. A track is in some of them, and a channel
    /// is in one layer.
    fn file_limits(
        &mut self,
        name: &str,
        defs: &[LayerDef],
        vary: &[VaryDef],
        files: &[&midisidious::Song],
    ) -> Vec<[u8; 16]> {
        let mut fail = |(file, line): (&String, usize), text: String| {
            self.errors.push(Note {
                file: file.clone(),
                line,
                text: format!("`{name}`: {text}"),
            })
        };
        let mut all: Vec<&str> = vec![];
        for t in files.iter().flat_map(|f| &f.tracks) {
            if !t.name.is_empty() && !all.contains(&&t.name[..]) {
                all.push(&t.name);
            }
        }
        let named = (defs.iter().map(|l| (&l.track, (&l.file, l.line))))
            .chain((vary.iter()).filter_map(|d| d.track.as_ref().map(|t| (t, (&d.file, d.line)))));
        for (track, place) in named.filter(|(t, _)| !all.contains(&&t[..])) {
            let there = if all.is_empty() {
                "its tracks have no names".to_string()
            } else {
                let names: Vec<String> = all.iter().map(|n| format!("\"{n}\"")).collect();
                format!("the tracks are {}", names.join(", "))
            };
            fail(place, format!("no track \"{track}\"; {there}"));
        }
        let limits: Vec<(String, u8)> = defs.iter().map(|l| (l.track.clone(), l.from)).collect();
        let mut out = vec![];
        for f in files {
            out.push(match crate::layers::of_file(f, &limits) {
                Ok(l) => l,
                Err((a, b, ch)) => {
                    if let Some(l) = defs.iter().find(|l| l.track == b) {
                        fail(
                            (&l.file, l.line),
                            format!(
                                "\"{a}\" and \"{b}\" share channel {ch} in {}: a channel has one limit",
                                f.name
                            ),
                        );
                    }
                    [0; 16]
                }
            });
        }
        out
    }

    /// `- sing ["TRACK"] [VOICE] [from "FILE"] [gain P%] [pan P%]
    /// [with melody]` (D 12.9).
    fn sing_item(&mut self, m: &mut MidiDef, text: &str) {
        let name = m.song.name.clone();
        let Some(words) = words(text) else {
            self.err(format!("`{name}`: `sing` has a quote without its pair"));
            return;
        };
        let mut s = Sing {
            track: None,
            voice: None,
            gain: 1.0,
            pan: None,
            melody: false,
            scope: self.scope(),
        };
        let mut from = None;
        let mut i = 0;
        while i < words.len() {
            let next = words.get(i + 1).copied();
            match (words[i], next) {
                (Word::Quoted(t), _) if i == 0 => {
                    s.track = Some(t.to_string());
                    i += 1;
                    continue;
                }
                (Word::Plain("from"), Some(Word::Quoted(f))) => from = Some(self.path(f)),
                (Word::Plain(k @ ("gain" | "pan")), Some(Word::Plain(arg))) => {
                    let Some(v) = self.get(arg, &[Kind::Percent]) else {
                        return;
                    };
                    if v.is_range() {
                        self.err(format!("`{name}`: `sing`'s {k} is not a range"));
                        return;
                    }
                    match k {
                        "gain" => s.gain = v.lo,
                        _ if (-1.0..=1.0).contains(&v.lo) => s.pan = Some(v.lo),
                        _ => {
                            self.err(format!("`{name}`: `sing`'s pan is -100%..100%"));
                            return;
                        }
                    }
                }
                (Word::Plain("with"), Some(Word::Plain("melody"))) => s.melody = true,
                (Word::Plain(v), _)
                    if i == s.track.is_some() as usize && v.contains(char::is_uppercase) =>
                {
                    s.voice = Some(v.to_string());
                    i += 1;
                    continue;
                }
                (Word::Plain(f) | Word::Quoted(f), _) => {
                    self.err(format!(
                        "`{name}`: unknown field `{f}`: `sing [\"TRACK\"] [VOICE] [from \"FILE\"] \
                         [gain P%] [pan P%] [with melody]`"
                    ));
                    return;
                }
            }
            i += 2;
        }
        if from.is_some() {
            if m.sing_from.is_some() || s.track.is_some() {
                self.err(format!(
                    "`{name}`: one `sing from` in a song, and not for one track"
                ));
                return;
            }
            m.sing_from = from;
            // `sing from "FILE"` alone only names the file
            if words.len() == 2 {
                return;
            }
        }
        if m.sing.iter().any(|x| x.track == s.track) {
            self.err(match &s.track {
                Some(t) => format!("`{name}`: `{t}` has its `sing` already"),
                None => format!("`{name}`: one `sing` for all the singers in a song"),
            });
            return;
        }
        m.sing.push(s);
    }

    /// The song's singers, read from its lyrics; an error tells why there
    /// are none.
    fn singers(
        &mut self,
        name: &str,
        data: &[u8],
        sing: &[Sing],
        sc: &Scope,
    ) -> Option<Vec<kuiskaaja::Singer>> {
        let note = |sc: &Scope, text: String| Note {
            file: sc.file.clone(),
            line: sc.line,
            text: format!("`{name}`: {text}"),
        };
        let song = match kuiskaaja::MidiSong::parse(data) {
            Ok(s) => s,
            Err(e) => {
                self.errors
                    .push(note(sc, format!("nothing to `sing`: {e}")));
                return None;
            }
        };
        for w in song.warnings {
            self.warnings.push(note(sc, w));
        }
        for s in sing {
            if let Some(t) = &s.track
                && !song.singers.iter().any(|x| x.name.trim() == t.trim())
            {
                let names: Vec<String> = song
                    .singers
                    .iter()
                    .map(|x| format!("`{}`", x.name.trim()))
                    .collect();
                self.errors.push(note(
                    &s.scope,
                    format!("no singer `{t}`; the file has {}", names.join(", ")),
                ));
                return None;
            }
        }
        Some(song.singers)
    }

    /// Looks up the voices that `sing` names, as [`Reader::resolve_curves`].
    fn resolve_singing(&mut self) {
        for r in std::mem::take(&mut self.sing_refs) {
            let mut found: Vec<Option<crate::bank::VoiceDef>> = vec![];
            let mut fine = true;
            for s in &r.sing {
                let sc = &s.scope;
                let voice = s.voice.as_ref().and_then(|v| {
                    let k = sc
                        .ns
                        .as_ref()
                        .and_then(|ns| self.bank.find_voice(&format!("{ns}.{v}")))
                        .or_else(|| self.bank.find_voice(v));
                    if k.is_none() {
                        fine = false;
                        self.errors.push(Note {
                            file: sc.file.clone(),
                            line: sc.line,
                            text: format!("`{}`: no voice `{v}`", self.bank.songs[r.song].name),
                        });
                    }
                    k.map(|k| self.bank.voices[k].clone())
                });
                found.push(voice);
            }
            if !fine {
                continue;
            }
            let all = r.sing.iter().position(|s| s.track.is_none());
            let mut parts = vec![];
            for singer in r.singers {
                let own = r.sing.iter().position(|s| {
                    s.track
                        .as_ref()
                        .is_some_and(|t| t.trim() == singer.name.trim())
                });
                // its own line, then the file's own choice, then everyone's
                let voice = own
                    .and_then(|k| found[k].clone())
                    .or_else(|| {
                        singer.voice.map(|voice| crate::bank::VoiceDef {
                            name: voice.name.into(),
                            voice,
                            bus: None,
                            gain: 1.0,
                        })
                    })
                    .or_else(|| all.and_then(|k| found[k].clone()));
                let Some(voice) = voice else {
                    let sc = &r.sing[own.or(all).unwrap_or(0)].scope;
                    self.errors.push(Note {
                        file: sc.file.clone(),
                        line: sc.line,
                        text: format!(
                            "`{}`: `{}` needs a voice: `- sing VOICE.X`",
                            self.bank.songs[r.song].name, singer.name
                        ),
                    });
                    fine = false;
                    break;
                };
                let of = |k: Option<usize>| k.map(|k| &r.sing[k]);
                let gain = of(all).map_or(1.0, |s| s.gain) * of(own).map_or(1.0, |s| s.gain);
                let pan = of(own).and_then(|s| s.pan).unwrap_or(singer.pan)
                    + of(all).and_then(|s| s.pan).unwrap_or(0.0);
                parts.push(crate::singing::Part::new(singer, &voice, gain, pan));
            }
            if !fine {
                continue;
            }
            let s = std::sync::Arc::new(crate::singing::Singing::new(parts));
            if r.preload {
                s.prepare();
            }
            self.bank.songs[r.song].singing = Some(s);
        }
    }

    /// `instrument INSTR.X [program P] [bank B] [drums [KIT]]` (D 12.3).
    fn instrument(&mut self, toks: &[&str]) -> Block {
        let Some(name) = toks.get(1) else {
            self.err("an instrument is `instrument NAME [program P] [bank B] [drums [KIT]]`");
            return Block::Other;
        };
        let mut d = InstrumentDef {
            name: self.full(name),
            program: None,
            bank: None,
            drums: None,
            keys: vec![],
            file: self.file.clone(),
            line: self.line,
        };
        let mut i = 2;
        while i < toks.len() {
            let arg = toks.get(i + 1).copied();
            match (toks[i], arg) {
                ("program", Some(p)) => match p.parse::<u8>() {
                    Ok(p @ 1..=128) => d.program = Some(p - 1),
                    _ => {
                        self.err(format!("`{}`: a program is 1–128", d.name));
                        return Block::Other;
                    }
                },
                ("bank", Some(b)) => d.bank = Some(b.to_string()),
                ("drums", kit) => {
                    d.drums = Some(kit.map(str::to_lowercase));
                    if kit.is_none() {
                        i -= 1;
                    }
                }
                (f, _) => {
                    self.err(format!("`{}`: unknown field `{f}`", d.name));
                    return Block::Other;
                }
            }
            i += 2;
        }
        Block::Instrument(Box::new(d))
    }

    fn finish_instrument(&mut self, d: InstrumentDef) {
        let mut keys = d.keys;
        if let Some(Some(kit)) = &d.drums {
            keys.insert(0, ("kit".into(), kit.clone()));
        }
        let recipe = Recipe {
            program: d.program,
            drums: d.drums.is_some(),
            bank: d.bank,
            keys,
        };
        let made = cook(&recipe, &[], d.line);
        match made {
            Ok((instrument, to)) => {
                let i = Instrument {
                    name: d.name,
                    instrument,
                    to,
                    recipe,
                };
                match self.bank.instruments.iter().position(|x| x.name == i.name) {
                    Some(k) => self.bank.instruments[k] = i,
                    None => self.bank.instruments.push(i),
                }
            }
            Err(e) => self.mds_error(&d.file, d.line, &d.name, &e),
        }
    }

    /// midisidious's error, at the line it names if it names one.
    fn mds_error(&mut self, file: &str, line: usize, who: &str, e: &str) {
        let (line, text) = match e
            .strip_prefix(ITEMS)
            .and_then(|r| r.strip_prefix(':'))
            .and_then(|r| r.split_once(": "))
            .and_then(|(n, rest)| Some((n.parse::<usize>().ok()?, rest)))
        {
            Some((at, rest)) => (at, rest.to_string()),
            None => (
                line,
                e.strip_prefix(ITEMS)
                    .unwrap_or(e)
                    .trim_start_matches(": ")
                    .to_string(),
            ),
        };
        self.errors.push(Note {
            file: file.to_string(),
            line,
            text: format!("`{who}`: {text}"),
        });
    }

    /// `suite NAME [bus N] [gain P%] [bank B]` (D 12.12): a song of parts.
    fn suite(&mut self, toks: &[&str]) -> Block {
        let Some(name) = toks.get(1) else {
            self.err("`suite` is `suite NAME [bus N] [gain P%] [bank B]`");
            return Block::Other;
        };
        let mut midi = self.midi_def(&self.full(name), Default::default());
        if !self.song_fields(&mut midi, &format!("suite {name}"), &toks[2..], false) {
            return Block::Other;
        }
        Block::Suite(Box::new(SuiteDef {
            midi,
            parts: vec![],
            moves: vec![],
        }))
    }

    /// `- part NAME "FILE"… [loop | then PART]`, `- PART to PART [via PART]
    /// [at now|beat|bar|end]`, or a setting for all the files as in `midi`.
    fn suite_item(&mut self, d: &mut SuiteDef, item: &str, toks: &[&str]) {
        let name = d.midi.song.name.clone();
        let line = self.line;
        if toks.first() == Some(&"part") {
            let Some(words) = words(item.trim_start().trim_start_matches("part")) else {
                self.err(format!("`{name}`: a part has a quote without its pair"));
                return;
            };
            let Some(Word::Plain(part)) = words.first().copied() else {
                self.err(format!("`{name}`: a part is `part NAME \"FILE\"…`"));
                return;
            };
            let mut p = PartDef {
                name: part.to_string(),
                files: vec![],
                looped: false,
                then: None,
                line,
            };
            let mut i = 1;
            while i < words.len() {
                match (words[i], words.get(i + 1)) {
                    (Word::Quoted(f), _) => p.files.push(self.path(f)),
                    (Word::Plain("loop"), _) => p.looped = true,
                    (Word::Plain("then"), Some(Word::Plain(t))) => {
                        p.then = Some(t.to_string());
                        i += 1;
                    }
                    (Word::Plain(f), _) => {
                        self.err(format!(
                            "`{name}.{part}`: unknown field `{f}`: \
                             `part NAME \"FILE\"… [loop | then PART]`"
                        ));
                        return;
                    }
                }
                i += 1;
            }
            let wrong = if p.files.is_empty() {
                Some("needs a \"FILE\"")
            } else if p.looped && p.then.is_some() {
                Some("either loops or goes on, not both")
            } else if d.parts.iter().any(|x| x.name == p.name) {
                Some("is in the suite already")
            } else {
                None
            };
            match wrong {
                Some(w) => self.err(format!("`{name}.{part}` {w}")),
                None => d.parts.push(p),
            }
            return;
        }
        if toks.get(1) == Some(&"to") {
            let mut m = MoveDef {
                from: toks[0].to_string(),
                to: toks.get(2).copied().unwrap_or("").to_string(),
                via: None,
                fill: None,
                at: None,
                line,
            };
            let mut i = 3;
            while i < toks.len() {
                match (toks[i], toks.get(i + 1)) {
                    ("via", Some(v)) => m.via = Some(v.to_string()),
                    ("fill", Some(v)) => m.fill = Some(v.to_string()),
                    ("at", Some(w)) => {
                        m.at = crate::suite::At::from_word(w);
                        if m.at.is_none() {
                            self.err(format!(
                                "`{name}`: `at {w}`: it is `now`, `beat`, `bar` or `end`"
                            ));
                            return;
                        }
                    }
                    (f, _) => {
                        self.err(format!(
                            "`{name}`: unknown field `{f}`: \
                             `PART to PART [via PART | fill PART] [at now|beat|bar|end]`"
                        ));
                        return;
                    }
                }
                i += 2;
            }
            use crate::suite::At;
            let wrong = if m.fill.is_none() {
                None
            } else if m.via.is_some() {
                Some("a change goes `via` a part or has a `fill`, not both")
            } else if matches!(m.at, Some(At::Now | At::Beat)) {
                Some("a `fill` plays up to a bar line: `at bar` or `at end`")
            } else {
                None
            };
            if let Some(w) = wrong {
                self.err(format!("`{name}`: {w}"));
                return;
            }
            if d.moves.iter().any(|x| x.from == m.from && x.to == m.to) {
                self.err(format!(
                    "`{name}`: `{} to {}` is there already",
                    m.from, m.to
                ));
                return;
            }
            d.moves.push(m);
            return;
        }
        if toks.first() == Some(&"sing") {
            self.err(format!("`{name}`: a suite does not `sing` yet"));
            return;
        }
        if toks.first() == Some(&"fit") {
            self.err(format!("`{name}`: `fit` is for a stinger, not for a suite"));
            return;
        }
        self.midi_item(&mut d.midi, item, toks);
    }

    fn finish_suite(&mut self, d: SuiteDef) {
        let SuiteDef { midi, parts, moves } = d;
        let (file, name) = (midi.file.clone(), midi.song.name.clone());
        let fail = |r: &mut Reader, line: usize, text: String| {
            r.errors.push(Note {
                file: file.clone(),
                line,
                text: format!("`{name}`: {text}"),
            })
        };
        if parts.is_empty() {
            fail(self, midi.line, "a suite needs a `part`".into());
            return;
        }
        let index = |n: &str| parts.iter().position(|p| p.name == n);
        let no_part = |n: &str| {
            let all: Vec<String> = parts.iter().map(|p| format!("`{}`", p.name)).collect();
            format!("no part `{n}`; the suite has {}", all.join(", "))
        };
        let before = self.errors.len();
        let banks = midisidious::Banks::builtin();
        // a file in many parts is read once
        let mut read: HashMap<std::path::PathBuf, std::sync::Arc<midisidious::Song>> =
            HashMap::new();
        let mut made = vec![];
        for p in &parts {
            let mut files = vec![];
            for path in &p.files {
                if let Some(s) = read.get(path) {
                    files.push(s.clone());
                    continue;
                }
                let data = match self.bytes(path) {
                    Ok(x) => x,
                    Err(e) => {
                        fail(self, p.line, format!("{}: {e}", path.display()));
                        continue;
                    }
                };
                let cfg = self.settings_beside(&name, path, &file, p.line);
                let shown = path.file_name().unwrap_or_default().to_string_lossy();
                let options = midisidious::SongOptions {
                    bank: midi.bank.clone(),
                    sections: midi.sections.clone(),
                    sections_file: Some(ITEMS.to_string()),
                    ..Default::default()
                };
                match midisidious::load_song(&shown, &data, cfg.as_deref(), &banks, &options) {
                    Ok(s) if s.beats.is_empty() => {
                        fail(self, p.line, format!("{shown} has no bars (SMPTE time)"));
                    }
                    Ok(s) => {
                        let s = std::sync::Arc::new(s);
                        read.insert(path.clone(), s.clone());
                        files.push(s);
                    }
                    Err(e) => {
                        self.mds_error(&file, p.line, &name, &e);
                        // a setting is all the files': its error is told once
                        let new = self.errors.pop();
                        self.errors.extend(new.filter(|n| !self.errors.contains(n)));
                    }
                }
            }
            let then = p.then.as_deref().and_then(|t| {
                if index(t).is_none() {
                    fail(self, p.line, no_part(t));
                }
                index(t)
            });
            made.push((files, then));
        }
        let mut rules = vec![];
        for m in &moves {
            let mut find = |n: &str| {
                if index(n).is_none() {
                    fail(self, m.line, no_part(n));
                }
                index(n)
            };
            let via = m.via.as_deref().map(&mut find);
            let fill = m.fill.as_deref().map(&mut find);
            let (Some(from), Some(to)) = (find(&m.from), find(&m.to)) else {
                continue;
            };
            if via == Some(None) || fill == Some(None) {
                continue;
            }
            let (via, fill) = (via.flatten(), fill.flatten());
            // a fill keeps the beat of what it plays over
            if let Some(f) = fill.and_then(|f| made[f].0.first())
                && let Some(s) =
                    (made[from].0.iter()).find(|s| (s.tempo / f.tempo - 1.0).abs() > 0.005)
            {
                let text = format!(
                    "the fill {} is at {:.0} bpm and {} at {:.0}: they play together",
                    f.name, f.tempo, s.name, s.tempo
                );
                fail(self, m.line, text);
            }
            rules.push(crate::suite::Move {
                from,
                to,
                via,
                fill,
                at: m.at,
            });
        }
        let mut layers = vec![];
        if self.errors.len() == before {
            let all: Vec<&midisidious::Song> =
                made.iter().flat_map(|m| &m.0).map(|f| &**f).collect();
            layers = self.file_layers(&name, (&midi.layers, &midi.vary), &all);
        }
        if self.errors.len() > before {
            return;
        }
        let mut layers = layers.into_iter();
        let k = self
            .bank
            .suites
            .iter()
            .position(|s| s.name == name)
            .unwrap_or(self.bank.suites.len());
        // the parts of a suite this one replaces are its own no more
        for s in &mut self.bank.songs {
            if s.part.is_some_and(|(s, _)| s == k) {
                s.part = None;
            }
        }
        let mut suite = crate::suite::Suite {
            name: name.clone(),
            parts: vec![],
            moves: rules,
        };
        for (i, (p, (files, then))) in parts.iter().zip(made).enumerate() {
            let song = Song {
                name: format!("{name}.{}", p.name),
                song: files[0].clone(),
                part: Some((k, i)),
                looped: p.looped,
                ..midi.song.clone()
            };
            if i == 0 {
                self.bank.add_song(Song {
                    name: name.clone(),
                    ..song.clone()
                });
            }
            let song = self.bank.add_song(song);
            suite.parts.push(crate::suite::Part {
                song,
                layers: layers.by_ref().take(files.len()).collect(),
                files,
                looped: p.looped,
                then,
            });
        }
        if k < self.bank.suites.len() {
            self.bank.suites[k] = suite;
        } else {
            self.bank.suites.push(suite);
        }
    }

    /// The `.mid.cfg` beside a MIDI file, if there is one.
    fn settings_beside(
        &mut self,
        name: &str,
        path: &std::path::Path,
        file: &str,
        line: usize,
    ) -> Option<String> {
        let beside = |r: &Reader, suffix: &str| {
            let mut p = path.to_path_buf().into_os_string();
            p.push(suffix);
            r.bytes(std::path::Path::new(&p))
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
        };
        beside(self, ".cfg").or_else(|| {
            // the name before 23.12.2026
            let old = beside(self, ".himmeli.cfg")?;
            let at = path.file_name().unwrap_or_default().to_string_lossy();
            self.warnings.push(Note {
                file: file.to_string(),
                line,
                text: format!(
                    "`{}`: the settings file {at}.himmeli.cfg is now called {at}.cfg",
                    name
                ),
            });
            Some(old)
        })
    }

    fn finish_midi(&mut self, m: MidiDef) {
        let MidiDef {
            mut song,
            path,
            file,
            line,
            loop_from,
            bank,
            sections,
            preload,
            mut sing,
            layers,
            vary,
            fit,
            sing_from,
        } = m;
        let fail = |r: &mut Reader, text: String| {
            r.errors.push(Note {
                file: file.clone(),
                line,
                text,
            })
        };
        let data = match self.bytes(&path) {
            Ok(d) => d,
            Err(e) => {
                fail(self, format!("`{}` ({}): {e}", song.name, path.display()));
                return;
            }
        };
        let cfg = self.settings_beside(&song.name, &path, &file, line);
        let shown = path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut mute = vec![];
        let own_words = sing_from.is_none();
        let singers = if sing.is_empty() && sing_from.is_none() {
            vec![]
        } else {
            let sc = sing.first().map_or(
                Scope {
                    ns: None,
                    file: file.clone(),
                    line,
                },
                |s| s.scope.clone(),
            );
            // `sing from` alone: the file's own voices
            if sing.is_empty() {
                sing.push(Sing {
                    track: None,
                    voice: None,
                    gain: 1.0,
                    pan: None,
                    melody: false,
                    scope: sc.clone(),
                });
            }
            let words = match &sing_from {
                Some(p) => match self.bytes(p) {
                    Ok(d) => d,
                    Err(e) => {
                        fail(self, format!("`{}` ({}): {e}", song.name, p.display()));
                        return;
                    }
                },
                None => data.clone(),
            };
            if sing_from.is_some() && !words.starts_with(b"MThd") {
                // a sound file: the singing itself, ready
                if let Some(s) = sing.iter().find(|s| s.track.is_some() || s.voice.is_some()) {
                    self.errors.push(Note {
                        file: s.scope.file.clone(),
                        line: s.scope.line,
                        text: format!(
                            "`{}`: a sound file sings with its own voices; `sing` takes no track or voice",
                            song.name
                        ),
                    });
                    return;
                }
                let all = &sing[0];
                match crate::singing::Singing::from_file(words, all.gain, all.pan.unwrap_or(0.0)) {
                    Ok(s) => {
                        let s = std::sync::Arc::new(s);
                        if preload {
                            s.prepare();
                        }
                        song.singing = Some(s);
                    }
                    Err(e) => {
                        let p = sing_from.unwrap_or_default();
                        fail(self, format!("`{}` ({}): {e}", song.name, p.display()));
                        return;
                    }
                }
                // it sings the song's own lyrics, if there are any
                if !all.melody
                    && let Ok(own) = kuiskaaja::MidiSong::parse(&data)
                {
                    mute = own.singers.iter().map(|x| (x.track, x.channel)).collect();
                }
                vec![]
            } else {
                match self.singers(&song.name, &words, &sing, &sc) {
                    Some(s) => s,
                    None => return,
                }
            }
        };
        // a singer has its melody: the instrument is silent
        let plays = |x: &kuiskaaja::Singer| {
            sing.iter()
                .any(|s| s.melody && s.track.as_ref().is_none_or(|t| t.trim() == x.name.trim()))
        };
        if own_words {
            mute = singers
                .iter()
                .filter(|x| !plays(x))
                .map(|x| (x.track, x.channel))
                .collect();
        }
        let options = midisidious::SongOptions {
            bank,
            sections,
            mute,
            sections_file: Some(ITEMS.to_string()),
            ..Default::default()
        };
        let banks = midisidious::Banks::builtin();
        match midisidious::load_song(&shown, &data, cfg.as_deref(), &banks, &options) {
            Ok(s) => {
                song.loop_from = loop_from.or(s.loop_ms).unwrap_or(0);
                if song.loop_from >= s.length_ms {
                    fail(
                        self,
                        format!(
                            "`{}`: the loop must start inside the song ({} ms)",
                            song.name, s.length_ms
                        ),
                    );
                    return;
                }
                if !layers.is_empty() || !vary.is_empty() {
                    if s.beats.is_empty() && !layers.is_empty() {
                        fail(
                            self,
                            format!(
                                "`{}`: layers need bars, and it has none (SMPTE time)",
                                song.name
                            ),
                        );
                        return;
                    }
                    let before = self.errors.len();
                    song.layers = self.file_layers(&song.name, (&layers, &vary), &[&s])[0];
                    if self.errors.len() > before {
                        return;
                    }
                }
                song.song = std::sync::Arc::new(s);
                let song = self.bank.add_song(song);
                self.sing_refs.retain(|r| r.song != song);
                self.fit_refs.retain(|r| r.0 != song);
                if let Some(fit) = fit {
                    self.fit_refs.push((song, fit));
                }
                if !singers.is_empty() {
                    self.sing_refs.push(SingRef {
                        song,
                        singers,
                        sing,
                        preload,
                    });
                }
            }
            // an item's error is told at its own line
            Err(e) => self.mds_error(&file, line, &song.name, &e),
        }
    }

    /// Looks up the curves that layers name, in the namespace they were
    /// written in.
    fn resolve_curves(&mut self) {
        let refs = std::mem::take(&mut self.curve_refs);
        let mut found = vec![None; refs.len()];
        for (k, (name, sc)) in refs.iter().enumerate() {
            found[k] = sc
                .ns
                .as_ref()
                .and_then(|ns| self.bank.find_curve(&format!("{ns}.{name}")))
                .or_else(|| self.bank.find_curve(name));
            if found[k].is_none() {
                self.errors.push(Note {
                    file: sc.file.clone(),
                    line: sc.line,
                    text: format!("no curve `{name}`"),
                });
            }
        }
        let get = |k: usize| found[k].unwrap_or(usize::MAX);
        for s in &mut self.bank.sfx {
            for l in &mut s.layers {
                if let Env::Curve(k) = l.env {
                    l.env = Env::Curve(get(k));
                }
                if let Some(f) = &mut l.filter
                    && let Some(k) = f.curve
                {
                    f.curve = Some(get(k));
                }
            }
        }
    }

    /// A curve that a layer names: an index into `curve_refs` until all
    /// is read.
    fn curve_ref(&mut self, name: &str) -> usize {
        let sc = self.scope();
        self.curve_refs.push((name.to_string(), sc));
        self.curve_refs.len() - 1
    }

    fn resolve_events(&mut self) {
        for (i, sc) in std::mem::take(&mut self.resolve) {
            let ns = &sc.ns;
            for k in 0..self.bank.sfx[i].events.len() {
                let name = self.bank.sfx[i].events[k].name.clone();
                let found = ns
                    .as_ref()
                    .and_then(|ns| self.bank.find(&format!("{ns}.{name}")))
                    .or_else(|| self.bank.find(&name));
                match found {
                    Some(j) if self.bank.sfx[j].looped => self.errors.push(Note {
                        file: sc.file.clone(),
                        line: sc.line,
                        text: format!("`{}`: the event `{name}` is a loop", self.bank.sfx[i].name),
                    }),
                    Some(j) => self.bank.sfx[i].events[k].sfx = j,
                    None => self.errors.push(Note {
                        file: sc.file.clone(),
                        line: sc.line,
                        text: format!(
                            "`{}`: no effect `{name}` for its event",
                            self.bank.sfx[i].name
                        ),
                    }),
                }
            }
        }
    }

    fn finish(&mut self, s: Sfx) {
        if s.layers.is_empty() {
            self.err(format!("`{}` has no layers", s.name));
            return;
        }
        if s.layers.len() > MAX_LAYERS {
            self.err(format!(
                "`{}` has {} layers with its steps; at most {MAX_LAYERS}",
                s.name,
                s.layers.len()
            ));
            return;
        }
        let holds = s
            .layers
            .iter()
            // a sound file and a note end by themselves
            .any(|l| {
                !matches!(l.env, Env::Perc { .. } | Env::Curve(_))
                    && !matches!(l.source, Source::Sample(_) | Source::Note(_))
            });
        if holds && !s.looped && s.length.is_none() {
            self.err(format!(
                "`{}`: a layer without `env A D` needs the effect's `length` or `loop`",
                s.name
            ));
            return;
        }
        if !s.events.is_empty() && !s.looped {
            self.err(format!(
                "`{}`: `events:` belongs to a `loop` effect",
                s.name
            ));
            return;
        }
        if s.events.len() > MAX_EVENTS {
            self.err(format!(
                "`{}` has {} events; at most {MAX_EVENTS}",
                s.name,
                s.events.len()
            ));
            return;
        }
        let has_events = !s.events.is_empty();
        let i = self.bank.add(s);
        if has_events {
            let sc = self.scope();
            self.resolve.push((i, sc));
        }
    }

    fn scope(&self) -> Scope {
        Scope {
            ns: self.namespace.clone(),
            file: self.file.clone(),
            line: self.line,
        }
    }

    fn full(&self, name: &str) -> String {
        match &self.namespace {
            Some(ns) => format!("{ns}.{name}"),
            None => name.to_string(),
        }
    }

    fn row(&mut self, t: &str) {
        if let Some(item) = t
            .strip_prefix("- ")
            .or(if t == "-" { Some("") } else { None })
        {
            let toks: Vec<&str> = item.split_whitespace().collect();
            match std::mem::replace(&mut self.block, Block::None) {
                Block::Sfx(mut s) => {
                    self.layer(&mut s, &toks);
                    self.block = Block::Sfx(s);
                }
                Block::Events(mut s) => {
                    self.event(&mut s, &toks);
                    self.block = Block::Events(s);
                }
                Block::Pending(s) => {
                    // an item after a blank line belongs to no block
                    self.warn(format!(
                        "`{}` ended at the blank line; this item belongs to no block",
                        s.name
                    ));
                    self.finish(s);
                    self.block = Block::Other;
                }
                Block::Constants => {
                    if let [name, v] = toks[..] {
                        self.constants.insert(name.to_string(), v.to_string());
                    }
                    self.block = Block::Constants;
                }
                Block::Settings => {
                    self.setting(&toks);
                    self.block = Block::Settings;
                }
                Block::Midi(mut m) => {
                    self.midi_item(&mut m, item, &toks);
                    self.block = Block::Midi(m);
                }
                Block::Suite(mut d) => {
                    self.suite_item(&mut d, item, &toks);
                    self.block = Block::Suite(d);
                }
                Block::Instrument(mut d) => {
                    if toks.is_empty() || !toks.len().is_multiple_of(2) {
                        self.err(format!("`{}`: the settings are `KEY VALUE` pairs", d.name));
                    } else {
                        let line = self.line;
                        d.line = d.line.min(line);
                        d.keys
                            .extend(toks.chunks(2).map(|p| (p[0].to_string(), p[1].to_string())));
                    }
                    self.block = Block::Instrument(d);
                }
                Block::Game => {
                    if toks.first() == Some(&"echo") {
                        self.echo(&toks[1..]);
                    }
                    self.block = Block::Game;
                }
                b => self.block = b,
            }
            return;
        }
        if t.ends_with(':') && !t.contains(' ') {
            // a sub-block: an effect has only `events:`
            match std::mem::replace(&mut self.block, Block::Other) {
                Block::Sfx(s) | Block::Pending(s) | Block::Events(s) if t == "events:" => {
                    self.block = Block::Events(s);
                }
                Block::Sfx(s) | Block::Pending(s) | Block::Events(s) => {
                    self.err(format!("`{}`: unknown sub-block `{t}`", s.name));
                    self.finish(s);
                }
                _ => {}
            }
            return;
        }
        self.end();
        let mut toks: Vec<&str> = t.split_whitespace().collect();
        // `override sfx STD.SFX.DOOR` replaces a library's sound: a later
        // block of the same name replaces the one before (D 4.5)
        if toks[0] == "override" && toks.len() > 1 {
            toks.remove(0);
        }
        match toks[0] {
            "namespace" if toks.len() == 2 => self.namespace = Some(toks[1].to_string()),
            "constants" => self.block = Block::Constants,
            "settings" => self.block = Block::Settings,
            "game" => self.block = Block::Game,
            "duck" => {
                self.duck(&toks);
                self.block = Block::Other;
            }
            "sfx" => match self.header(&toks) {
                Some(s) => self.block = Block::Sfx(s),
                None => self.block = Block::Other,
            },
            "bus" => {
                self.bus(&toks);
                self.block = Block::Other;
            }
            "room" => {
                self.room(&toks);
                self.block = Block::Other;
            }
            "curve" => self.block = self.curve(&toks),
            "wave" if toks.len() == 2 => self.block = Block::Wave(self.full(toks[1]), vec![]),
            "wave" => {
                self.err("a wave is `wave NAME`; the drawing follows");
                self.block = Block::Other;
            }
            "midi" => self.block = self.midi(t),
            "suite" => self.block = self.suite(&toks),
            "instrument" => self.block = self.instrument(&toks),
            "voice" => {
                self.voice(&toks);
                self.block = Block::Other;
            }
            "preload" if toks.get(1) == Some(&"midi") => {
                self.block = self.midi(t.strip_prefix("preload").unwrap_or(t).trim_start());
                if let Block::Midi(m) = &mut self.block {
                    m.preload = true;
                }
            }
            "audio" | "preload" => {
                self.audio(t);
                self.block = Block::Other;
            }
            "workdir" => {
                self.set_workdir(t);
                self.block = Block::Other;
            }
            _ => self.block = Block::Other,
        }
    }

    /// A value of one of `kinds`, through a constant if the token names one.
    fn get(&mut self, tok: &str, kinds: &[Kind]) -> Option<Var> {
        let text = self
            .constants
            .get(tok)
            .cloned()
            .unwrap_or_else(|| tok.to_string());
        match value::parse(&text) {
            Ok(v) if kinds.contains(&v.kind) => Some(v),
            Ok(v) => {
                let want: Vec<String> = kinds.iter().map(|k| k.to_string()).collect();
                self.err(format!(
                    "`{tok}` is {}; expected {}",
                    v.kind,
                    want.join(" or ")
                ));
                None
            }
            Err(e) => {
                self.err(e);
                None
            }
        }
    }

    fn get_bus(&mut self, tok: &str) -> Option<usize> {
        let v = self.get(tok, &[Kind::Int])?;
        if v.is_range() || !(0.0..BUSES as f32).contains(&v.lo) {
            self.err(format!("bus `{tok}` is not 0..{}", BUSES - 1));
            return None;
        }
        Some(v.lo as usize)
    }

    fn header(&mut self, toks: &[&str]) -> Option<Sfx> {
        let Some(name) = toks.get(1) else {
            self.err("`sfx` needs a name");
            return None;
        };
        let mut s = Sfx {
            name: self.full(name),
            bus: 0,
            gain: Var::fixed(Kind::Percent, 1.0),
            max: None,
            gap: 0.0,
            priority: 5,
            length: None,
            pitch: Var::fixed(Kind::Semis, 0.0),
            looped: false,
            layers: vec![],
            events: vec![],
        };
        let mut i = 2;
        while i < toks.len() {
            let arg = toks.get(i + 1).copied().unwrap_or("");
            match toks[i] {
                "loop" => {
                    s.looped = true;
                    i += 1;
                    continue;
                }
                "bus" => s.bus = self.get_bus(arg)?,
                "gain" => s.gain = self.get(arg, &[Kind::Percent])?,
                "pitch" => {
                    let v = self.get(arg, &[Kind::Semis, Kind::Cents])?;
                    let k = if v.kind == Kind::Cents { 0.01 } else { 1.0 };
                    s.pitch = Var {
                        kind: Kind::Semis,
                        lo: v.lo * k,
                        hi: v.hi * k,
                    };
                }
                "max" => s.max = Some(self.get(arg, &[Kind::Int])?.lo.max(1.0) as u32),
                "gap" => s.gap = self.get(arg, &[Kind::Time])?.lo,
                "priority" => {
                    let p = self.get(arg, &[Kind::Int])?.lo;
                    if !(0.0..=9.0).contains(&p) {
                        self.err("`priority` is 0..9");
                        return None;
                    }
                    s.priority = p as u8;
                }
                "length" => s.length = Some(self.get(arg, &[Kind::Time])?),
                f => {
                    self.err(format!("`sfx {name}`: unknown field `{f}`"));
                    return None;
                }
            }
            i += 2;
        }
        Some(s)
    }

    /// `voice NAME [base PRESET] [pitch HZ] [formant P%] [rate P%]
    /// [breath P%] [range P%] [natural P%] [whisper] [language fi] [bus N]
    /// [gain P%]`
    /// (RLML-aanipiiri 7): a kuiskaaja voice from one of its presets
    /// (`mies` without `base`).
    fn voice(&mut self, toks: &[&str]) {
        let Some(name) = toks.get(1) else {
            self.err("a voice is `voice NAME [base PRESET] [pitch HZ] …`");
            return;
        };
        let full = self.full(name);
        let mut v = VoiceDef {
            name: full.clone(),
            voice: kuiskaaja::VOICES[0],
            bus: None,
            gain: 1.0,
        };
        // the preset first, whatever the fields' order
        if let Some(b) = toks.iter().position(|t| *t == "base") {
            let Some(preset) = toks.get(b + 1).and_then(|p| kuiskaaja::Voice::by_name(p)) else {
                let names: Vec<&str> = kuiskaaja::VOICES.iter().map(|v| v.name).collect();
                self.err(format!(
                    "`voice {full}`: `base` is one of kuiskaaja's voices: {}",
                    names.join(", ")
                ));
                return;
            };
            v.voice = preset;
        }
        let mut i = 2;
        while i < toks.len() {
            let field = toks[i];
            if field == "whisper" {
                v.voice.whisper = true;
                i += 1;
                continue;
            }
            let Some(&arg) = toks.get(i + 1) else {
                self.err(format!("`voice {full}`: `{field}` needs a value"));
                return;
            };
            i += 2;
            if field == "base" {
                continue;
            }
            // kuiskaaja speaks Finnish (RLML-aanipiiri 7)
            if field == "language" {
                if arg != "fi" {
                    self.warn(format!(
                        "`voice {full}`: kuiskaaja speaks only `fi`, so this voice is silent"
                    ));
                    return;
                }
                continue;
            }
            if field == "bus" {
                match arg.parse::<usize>() {
                    Ok(b) if b < BUSES => v.bus = Some(b),
                    _ => {
                        self.err(format!("`voice {full}`: a bus is 0–{}", BUSES - 1));
                        return;
                    }
                }
                continue;
            }
            let kind = if field == "pitch" {
                Kind::Freq
            } else {
                Kind::Percent
            };
            let Some(x) = self.get(arg, &[kind]) else {
                return;
            };
            if x.is_range() {
                self.err(format!("`voice {full}`: a voice's values are not ranges"));
                return;
            }
            let x = x.lo;
            match field {
                "pitch" => v.voice.f0 = x.clamp(40.0, 600.0),
                "formant" => v.voice.fscale = x.clamp(0.5, 2.0),
                "rate" => v.voice.speed = x.clamp(0.3, 3.0),
                "breath" => v.voice.breath = x.clamp(0.0, 1.0),
                "range" => v.voice.range = x.clamp(0.0, 3.0),
                "natural" => v.voice.natural = x.clamp(0.0, 1.0),
                "gain" => v.gain = x.max(0.0),
                f => {
                    self.err(format!("`voice {full}`: unknown field `{f}`"));
                    return;
                }
            }
        }
        self.bank.add_voice(v);
    }

    fn room(&mut self, toks: &[&str]) {
        let Some(name) = toks.get(1) else {
            self.err("`room` needs a name");
            return;
        };
        let mut room = Room {
            name: self.full(name),
            reverb: 0.0,
            size: 0.5,
            damp: 0.5,
            predelay: 0.0,
        };
        let mut i = 2;
        while i < toks.len() {
            let Some(&arg) = toks.get(i + 1) else {
                self.err(format!("`room {name}`: `{}` needs a value", toks[i]));
                return;
            };
            let kind = if toks[i] == "predelay" {
                Kind::Time
            } else {
                Kind::Percent
            };
            let Some(v) = self.get(arg, &[kind]) else {
                return;
            };
            if v.is_range() {
                self.err(format!("`room {name}`: a room's values are not ranges"));
                return;
            }
            match toks[i] {
                "reverb" => room.reverb = v.lo,
                "size" => room.size = v.lo.clamp(0.0, 1.0),
                "damp" => room.damp = v.lo.clamp(0.0, 1.0),
                "predelay" => {
                    if v.lo > crate::dsp::MAX_PREDELAY {
                        self.err(format!("`room {name}`: `predelay` is at most 250ms"));
                        return;
                    }
                    room.predelay = v.lo;
                }
                f => {
                    self.err(format!("`room {name}`: unknown field `{f}`"));
                    return;
                }
            }
            i += 2;
        }
        self.bank.add_room(room);
    }

    /// An `events:` row: `- SFX every 2s..9s [pan P] [gain P]`.
    fn event(&mut self, s: &mut Sfx, toks: &[&str]) {
        let name = s.name.clone();
        let (Some(&sfx), Some(&"every"), Some(&every)) = (toks.first(), toks.get(1), toks.get(2))
        else {
            self.err(format!(
                "`{name}`: an event is `- SFX every TIME [pan P] [gain P]`"
            ));
            return;
        };
        let Some(every) = self.get(every, &[Kind::Time]) else {
            return;
        };
        if every.lo <= 0.0 {
            self.err(format!("`{name}`: an event's interval is above 0"));
            return;
        }
        let mut e = Event {
            name: sfx.to_string(),
            sfx: usize::MAX,
            every,
            pan: None,
            gain: None,
        };
        let mut i = 3;
        while i < toks.len() {
            let Some(&arg) = toks.get(i + 1) else {
                self.err(format!("`{name}`: `{}` needs a value", toks[i]));
                return;
            };
            match toks[i] {
                "pan" => {
                    e.pan = Some(match self.get(arg, &[Kind::Percent]) {
                        Some(v) => v,
                        None => return,
                    })
                }
                "gain" => {
                    e.gain = Some(match self.get(arg, &[Kind::Percent]) {
                        Some(v) => v,
                        None => return,
                    })
                }
                f => {
                    self.err(format!("`{name}`: unknown event field `{f}`"));
                    return;
                }
            }
            i += 2;
        }
        s.events.push(e);
    }

    fn bus(&mut self, toks: &[&str]) {
        let Some(n) = toks.get(1).and_then(|t| self.get_bus(t)) else {
            return;
        };
        let mut i = 2;
        while i + 1 < toks.len() {
            match toks[i] {
                "volume" => {
                    if let Some(v) = self.get(toks[i + 1], &[Kind::Percent]) {
                        self.bank.buses[n].volume = v.lo;
                    }
                }
                "reverb" => {
                    if let Some(v) = self.get(toks[i + 1], &[Kind::Percent]) {
                        self.bank.buses[n].reverb = v.lo;
                    }
                }
                "echo" => {
                    if let Some(v) = self.get(toks[i + 1], &[Kind::Percent]) {
                        self.bank.buses[n].echo = v.lo;
                    }
                }
                "role" => match Role::from_word(toks[i + 1]) {
                    Some(r) => self.bank.buses[n].role = r,
                    None => self.err(format!(
                        "`bus`: `role` is sfx, music, speech or ambience, not `{}`",
                        toks[i + 1]
                    )),
                },
                f => self.err(format!("`bus`: unknown field `{f}`")),
            }
            i += 2;
        }
    }

    /// `curve NIMI length AIKA`; the drawing follows.
    fn curve(&mut self, toks: &[&str]) -> Block {
        let (Some(name), Some(&"length"), Some(t), None) =
            (toks.get(1), toks.get(2), toks.get(3), toks.get(4))
        else {
            self.err("a curve is `curve NAME length TIME`");
            return Block::Other;
        };
        let Some(v) = self.get(t, &[Kind::Time]) else {
            return Block::Other;
        };
        if v.is_range() || v.lo <= 0.0 {
            self.err(format!("`curve {name}`: `length` is one time over 0"));
            return Block::Other;
        }
        Block::Curve(
            Curve {
                name: self.full(name),
                length: v.lo,
                points: vec![],
            },
            vec![],
        )
    }

    /// A row of the player's `settings` (D 12.11). Other rows of the block
    /// (the engine's own settings) are not the circuit's.
    fn setting(&mut self, toks: &[&str]) {
        let percent = |r: &mut Reader, v: &str| -> Option<f32> {
            let p = r.get(v, &[Kind::Percent])?;
            if p.is_range() || !(0.0..=1.0).contains(&p.lo) {
                r.err(format!("`{}`: a volume is 0..100%", toks[0]));
                return None;
            }
            Some(p.lo)
        };
        match toks {
            ["volume", v] => {
                if let Some(p) = percent(self, v) {
                    self.bank.volume = p;
                }
            }
            ["speech", "off"] => self.bank.speech = Speech::Off,
            ["speech", "on"] => self.bank.speech = Speech::Say,
            ["speech", "all"] => self.bank.speech = Speech::All,
            ["speech", ..] => self.err("`speech` is off, on or all"),
            ["narrator", n] => self.bank.narrator = n.to_string(),
            [k, v] if k.starts_with("volume_") => match Role::from_word(&k[7..]) {
                Some(r) => {
                    if let Some(p) = percent(self, v) {
                        self.bank.player[r.index()] = p;
                    }
                }
                None => self.err(format!(
                    "unknown volume `{k}`: volume_sfx, volume_music, volume_speech or volume_ambience"
                )),
            },
            _ => {}
        }
    }

    /// `duck VÄYLÄT under LÄHDE to P% [attack AIKA] [release AIKA]`.
    fn duck(&mut self, toks: &[&str]) {
        let Some(under) = toks.iter().position(|&t| t == "under") else {
            self.err("`duck` needs `under SOURCE`");
            return;
        };
        if under == 1 {
            self.err("`duck` needs the buses it ducks");
            return;
        }
        let mut targets = 0u16;
        for t in &toks[1..under] {
            let Some(b) = self.get_bus(t) else {
                return;
            };
            targets |= 1 << b;
        }
        let Some(&src) = toks.get(under + 1) else {
            self.err("`duck … under` needs a bus or a sound");
            return;
        };
        // a number or a constant is a bus, any other name a sound
        let bus_like = self.constants.contains_key(src) || src.parse::<i64>().is_ok();
        let source = if bus_like {
            let Some(b) = self.get_bus(src) else {
                return;
            };
            if targets & (1 << b) != 0 {
                self.err(format!("`duck`: bus `{src}` cannot duck under itself"));
                return;
            }
            DuckSource::Bus(b)
        } else {
            DuckSource::Sfx(usize::MAX)
        };
        let mut d = Duck {
            targets,
            source,
            name: src.to_string(),
            to: f32::NAN,
            attack: 0.05,
            release: 0.3,
        };
        let mut i = under + 2;
        while i < toks.len() {
            let Some(&arg) = toks.get(i + 1) else {
                self.err(format!("`duck`: `{}` needs a value", toks[i]));
                return;
            };
            let kind = if toks[i] == "to" {
                Kind::Percent
            } else {
                Kind::Time
            };
            let Some(v) = self.get(arg, &[kind]) else {
                return;
            };
            if v.is_range() {
                self.err("`duck`: its values are not ranges");
                return;
            }
            match toks[i] {
                "to" if (0.0..=1.0).contains(&v.lo) => d.to = v.lo,
                "to" => {
                    self.err("`duck`: `to` is 0..100%");
                    return;
                }
                "attack" => d.attack = v.lo,
                "release" => d.release = v.lo,
                f => {
                    self.err(format!("`duck`: unknown field `{f}`"));
                    return;
                }
            }
            i += 2;
        }
        if d.to.is_nan() {
            self.err("`duck` needs `to P%`");
            return;
        }
        if self.bank.ducks.len() >= MAX_DUCKS {
            self.err(format!("at most {MAX_DUCKS} `duck` rules"));
            return;
        }
        self.bank.ducks.push(d);
        let sc = self.scope();
        self.duck_ns.push(sc);
    }

    /// `echo AIKA [feedback P%] [damp P%]` in the `game` block.
    fn echo(&mut self, toks: &[&str]) {
        let Some(&t) = toks.first() else {
            self.err("`echo` needs a time: milliseconds or a note as `3/16`");
            return;
        };
        let mut e = self.bank.echo;
        if let Some((n, d)) = t.split_once('/') {
            match (n.parse::<u32>(), d.parse::<u32>()) {
                (Ok(n), Ok(d)) if (1..=32).contains(&n) && [1, 2, 4, 8, 16, 32].contains(&d) => {
                    e.time = EchoTime::Note(n, d);
                }
                _ => {
                    self.err(format!(
                        "`echo {t}`: a note is N/D with N 1..32 and D 1, 2, 4, 8, 16 or 32"
                    ));
                    return;
                }
            }
        } else {
            let Some(v) = self.get(t, &[Kind::Time]) else {
                return;
            };
            if v.is_range() || v.lo <= 0.0 || v.lo > crate::dsp::MAX_ECHO {
                self.err(format!("`echo {t}`: the time is 1ms..2s"));
                return;
            }
            e.time = EchoTime::Seconds(v.lo);
        }
        let mut i = 1;
        while i < toks.len() {
            let Some(v) = toks.get(i + 1).and_then(|a| self.get(a, &[Kind::Percent])) else {
                self.err(format!("`echo`: `{}` needs a percent", toks[i]));
                return;
            };
            match toks[i] {
                "feedback" if v.lo <= 0.95 => e.feedback = v.lo,
                "feedback" => {
                    self.err("`echo`: `feedback` is at most 95%");
                    return;
                }
                "damp" => e.damp = v.lo.clamp(0.0, 1.0),
                f => {
                    self.err(format!("`echo`: unknown field `{f}`"));
                    return;
                }
            }
            i += 2;
        }
        self.bank.echo = e;
    }

    /// Makes the stingers that `fit` a song, now that every song is read.
    fn resolve_fits(&mut self) {
        for (song, fit) in std::mem::take(&mut self.fit_refs) {
            let (to, except, sc) = (fit.song, fit.except, fit.scope);
            let ns = sc.ns.as_ref();
            let found = ns
                .and_then(|ns| self.bank.find_song(&format!("{ns}.{to}")))
                .or_else(|| self.bank.find_song(&to));
            let Some(music) = found else {
                self.errors.push(Note {
                    file: sc.file,
                    line: sc.line,
                    text: format!("`{}`: `fit {to}`: no such song", self.bank.songs[song].name),
                });
                continue;
            };
            let mut files = vec![];
            match self.bank.songs[music].part {
                Some((s, _)) => {
                    // a file of many parts has its first follower
                    for p in &self.bank.suites[s].parts {
                        for (k, f) in p.files.iter().enumerate() {
                            if !files.iter().any(|(g, _)| std::sync::Arc::ptr_eq(g, f)) {
                                let next = &p.files[(k + 1) % p.files.len()];
                                files.push((f.clone(), next.clone()));
                            }
                        }
                    }
                }
                None => {
                    let s = &self.bank.songs[music].song;
                    files.push((s.clone(), s.clone()));
                }
            }
            let sting = self.bank.songs[song].song.clone();
            if let Some(x) = except
                .iter()
                .find(|x| sting.tracks.iter().all(|t| t.name != **x))
            {
                self.errors.push(Note {
                    file: sc.file,
                    line: sc.line,
                    text: format!("`{}`: `fit`: no track \"{x}\"", self.bank.songs[song].name),
                });
                continue;
            }
            let fit = crate::fit::Fit::new(&sting, &except, &files);
            self.bank.songs[song].fit = Some(std::sync::Arc::new(fit));
        }
    }

    /// Looks up the sounds that `duck` rules listen to.
    fn resolve_ducks(&mut self) {
        for k in 0..self.bank.ducks.len() {
            if let DuckSource::Sfx(_) = self.bank.ducks[k].source {
                let name = self.bank.ducks[k].name.clone();
                let sc = self.duck_ns[k].clone();
                let found = sc
                    .ns
                    .as_ref()
                    .and_then(|ns| self.bank.find(&format!("{ns}.{name}")))
                    .or_else(|| self.bank.find(&name));
                let song = || {
                    sc.ns
                        .as_ref()
                        .and_then(|ns| self.bank.find_song(&format!("{ns}.{name}")))
                        .or_else(|| self.bank.find_song(&name))
                };
                let found = found
                    .map(DuckSource::Sfx)
                    .or_else(|| song().map(DuckSource::Song));
                match found {
                    Some(s) => self.bank.ducks[k].source = s,
                    None => self.errors.push(Note {
                        file: sc.file.clone(),
                        line: sc.line,
                        text: format!("`duck … under {name}`: no such sound or song"),
                    }),
                }
            }
        }
    }

    fn layer(&mut self, s: &mut Sfx, toks: &[&str]) {
        let first = s.layers.is_empty();
        let name = s.name.clone();
        let Some(&src) = toks.first() else {
            self.err(format!("`{name}`: an empty layer"));
            return;
        };
        let mut note = None;
        let source = match src {
            "note" => Source::Note(self.bank.notes.len()),
            "sine" => Source::Sine,
            "triangle" => Source::Triangle,
            "saw" => Source::Saw,
            "pulse" => Source::Pulse,
            "noise" => Source::Noise(NoiseKind::White),
            "wave" => Source::Wave(usize::MAX),
            "sample" => Source::Sample(usize::MAX),
            "speech" => {
                self.err(format!("`{name}`: the `{src}` source is not played yet"));
                return;
            }
            _ => {
                self.err(format!("`{name}`: unknown source `{src}`"));
                return;
            }
        };
        let pc = |v: f32| Var::fixed(Kind::Percent, v);
        let mut l = plain_layer(source);
        let mut steps: Option<(f32, Vec<i8>)> = None;
        let mut i = 1;
        let at = |i: usize| toks.get(i).copied().unwrap_or("");
        if matches!(source, Source::Wave(_) | Source::Sample(_)) {
            if at(1).is_empty() {
                self.err(format!("`{name}`: `{src}` needs a name"));
                return;
            }
            l.source = if src == "wave" {
                let sc = self.scope();
                Source::Wave(Self::refer(&mut self.wave_refs, at(1), sc))
            } else {
                let sc = self.scope();
                Source::Sample(Self::refer(&mut self.sample_refs, at(1), sc))
            };
            i = 2;
        }
        if source == Source::Pulse && at(i).ends_with('%') {
            let Some(w) = self.get(at(i), &[Kind::Percent]) else {
                return;
            };
            if w.lo < 0.01 || w.hi > 0.99 {
                self.err(format!("`{name}`: pulse width is 1..99%"));
                return;
            }
            l.width = w;
            i += 1;
        }
        if src == "note" {
            let Some((n, pitch, next)) = self.note_head(&name, toks) else {
                return;
            };
            note = Some(n);
            l.pitch = pitch;
            i = next;
        }
        if let Source::Noise(_) = source {
            let kind = match at(i) {
                "white" => Some(NoiseKind::White),
                "pink" => Some(NoiseKind::Pink),
                "brown" => Some(NoiseKind::Brown),
                "metal" => Some(NoiseKind::Metal),
                _ => None,
            };
            if let Some(k) = kind {
                l.source = Source::Noise(k);
                i += 1;
            }
        }
        if note.is_none()
            && let Ok(v) = value::parse(
                self.constants
                    .get(at(i))
                    .map(String::as_str)
                    .unwrap_or(at(i)),
            )
        {
            match v.kind {
                Kind::Freq | Kind::Note => {
                    l.pitch = Pitch::Hz(v);
                    i += 1;
                }
                Kind::Semis => {
                    l.pitch = Pitch::Semis(v);
                    i += 1;
                }
                _ => {}
            }
        }
        let pitch = [Kind::Freq, Kind::Note];
        macro_rules! get {
            ($k:expr) => {{
                let t = at(i);
                i += 1;
                match self.get(t, $k) {
                    Some(v) => v,
                    None => return,
                }
            }};
        }
        while i < toks.len() {
            let field = toks[i];
            i += 1;
            if let Some(n) = note.as_mut() {
                match field {
                    "vel" => {
                        let v = get!(&[Kind::Int]);
                        if v.lo < 1.0 || v.hi > 127.0 {
                            self.err(format!("`{name}`: `vel` is 1–127"));
                            return;
                        }
                        (n.vel, n.vel_to) = (v.lo as u8, v.hi as u8);
                        continue;
                    }
                    "hold" => {
                        n.hold = Some(get!(&[Kind::Time]));
                        continue;
                    }
                    "tune" => {
                        let v = get!(&[Kind::Semis, Kind::Cents]);
                        let k = if v.kind == Kind::Cents { 0.01 } else { 1.0 };
                        l.tune = Var {
                            kind: Kind::Semis,
                            lo: v.lo * k,
                            hi: v.hi * k,
                        };
                        continue;
                    }
                    "with" => {
                        // the instrument's own settings, to the row's end
                        let rest = &toks[i..];
                        if rest.is_empty() || !rest.len().is_multiple_of(2) {
                            self.err(format!(
                                "`{name}`: `with` takes pairs of an instrument's settings (`with fm_index 3`)"
                            ));
                            return;
                        }
                        n.with = rest
                            .chunks(2)
                            .map(|p| (p[0].to_string(), p[1].to_string()))
                            .collect();
                        break;
                    }
                    "pwm" | "fm" | "sync" => {
                        self.err(format!(
                            "`{name}`: a `note` takes `{field}` from its instrument (`with {} …`)",
                            if field == "fm" { "fm_index" } else { field }
                        ));
                        return;
                    }
                    _ => {}
                }
            }
            if field == "fm"
                && s.layers
                    .last()
                    .is_some_and(|p| matches!(p.source, Source::Note(_)))
            {
                self.err(format!(
                    "`{name}`: a `note` does not modulate the next layer's `fm`"
                ));
                return;
            }
            match field {
                "glide" => {
                    let t = at(i);
                    let target = match value::parse(
                        self.constants.get(t).map(String::as_str).unwrap_or(t),
                    ) {
                        Ok(v) if v.kind == Kind::Semis => {
                            i += 1;
                            Glide::Semis(v)
                        }
                        _ => Glide::Hz(get!(&pitch)),
                    };
                    l.glide = Some((target, get!(&[Kind::Time])));
                }
                "vibrato" => {
                    let rate = get!(&[Kind::Freq]);
                    let depth = get!(&[Kind::Cents]);
                    let mut after = Var::fixed(Kind::Time, 0.0);
                    if at(i) == "after" {
                        i += 1;
                        after = get!(&[Kind::Time]);
                    }
                    l.vibrato = Some((rate, depth, after));
                }
                "steps" => {
                    let time = get!(&[Kind::Time]);
                    let mut st = vec![];
                    while let Ok(n) = at(i).parse::<i8>() {
                        st.push(n);
                        i += 1;
                    }
                    if st.is_empty() || st.len() > 16 {
                        self.err(format!("`{name}`: `steps` takes 1..16 semitone steps"));
                        return;
                    }
                    if at(i) == "loop" {
                        i += 1;
                        let mut a = [0i8; 16];
                        a[..st.len()].copy_from_slice(&st);
                        l.step_loop = Some((a, st.len() as u8, time));
                    } else {
                        steps = Some((time.lo, st));
                    }
                }
                "pwm" => l.pwm = Some((get!(&[Kind::Freq]), get!(&[Kind::Percent]))),
                "fm" | "ring" | "sync" if first => {
                    self.err(format!(
                        "`{name}`: `{field}` on the first layer has no layer before it"
                    ));
                    return;
                }
                "fm" => l.fm = Some((get!(&[Kind::Ratio, Kind::Int]), get!(&[Kind::Percent]))),
                "ring" => l.ring = true,
                "sync" => l.sync = true,
                "drive" => l.drive = get!(&[Kind::Percent]),
                "low" | "high" | "band" | "notch" => {
                    let kind = match field {
                        "low" => FilterKind::Low,
                        "high" => FilterKind::High,
                        "band" => FilterKind::Band,
                        _ => FilterKind::Notch,
                    };
                    if l.filter.is_some() {
                        self.err(format!("`{name}`: a layer has one filter"));
                        return;
                    }
                    l.filter = Some(Filter {
                        kind,
                        cutoff: get!(&pitch),
                        q: Var::fixed(Kind::Ratio, 0.7),
                        sweep: None,
                        track: pc(0.0),
                        curve: None,
                    });
                }
                "q" | "sweep" | "track" | "cutoff" if l.filter.is_none() => {
                    self.err(format!(
                        "`{name}`: `{field}` comes after the filter (`low 2khz`)"
                    ));
                    return;
                }
                "q" => {
                    let q = get!(&[Kind::Ratio, Kind::Int]);
                    l.filter.as_mut().unwrap().q = q;
                }
                "sweep" if l.filter.as_ref().unwrap().curve.is_some() => {
                    self.err(format!("`{name}`: `sweep` or `cutoff CURVE`, not both"));
                    return;
                }
                "sweep" => {
                    let sw = (get!(&pitch), get!(&[Kind::Time]));
                    l.filter.as_mut().unwrap().sweep = Some(sw);
                }
                "track" => {
                    let t = get!(&[Kind::Percent]);
                    l.filter.as_mut().unwrap().track = t;
                }
                "cutoff" => {
                    let c = at(i);
                    if c.is_empty() || l.filter.as_ref().unwrap().sweep.is_some() {
                        self.err(format!(
                            "`{name}`: `cutoff CURVE` needs a curve, and no `sweep`"
                        ));
                        return;
                    }
                    let k = self.curve_ref(c);
                    l.filter.as_mut().unwrap().curve = Some(k);
                    i += 1;
                }
                "env" => {
                    if at(i).starts_with(|c: char| c.is_ascii_uppercase())
                        && value::note(at(i)).is_none()
                        && !self.constants.contains_key(at(i))
                    {
                        l.env = Env::Curve(self.curve_ref(at(i)));
                        i += 1;
                        continue;
                    }
                    let attack = get!(&[Kind::Time]);
                    let decay = get!(&[Kind::Time]);
                    let sustain_next = {
                        let t = at(i);
                        let t = self.constants.get(t).map(String::as_str).unwrap_or(t);
                        matches!(value::parse(t), Ok(v) if v.kind == Kind::Percent)
                    };
                    l.env = if sustain_next {
                        let sustain = get!(&[Kind::Percent]);
                        let release = get!(&[Kind::Time]);
                        Env::Adsr {
                            attack,
                            decay,
                            sustain,
                            release,
                        }
                    } else {
                        Env::Perc { attack, decay }
                    };
                }
                "gain" => l.gain = get!(&[Kind::Percent]),
                "pan" => l.pan = get!(&[Kind::Percent]),
                "delay" => l.delay = get!(&[Kind::Time]),
                "reverb" => l.reverb = get!(&[Kind::Percent]),
                "lfo" => match at(i) {
                    "gain" => {
                        i += 1;
                        l.lfo_gain = Some((get!(&[Kind::Freq]), get!(&[Kind::Percent])));
                    }
                    "cutoff" => {
                        i += 1;
                        if l.filter.is_none() {
                            self.err(format!("`{name}`: `lfo cutoff` comes after the filter"));
                            return;
                        }
                        l.lfo_cutoff = Some((get!(&[Kind::Freq]), get!(&[Kind::Freq])));
                    }
                    t => {
                        self.err(format!(
                            "`{name}`: `lfo` takes `gain` or `cutoff`, not `{t}`"
                        ));
                        return;
                    }
                },
                f => {
                    self.err(format!("`{name}`: unknown field `{f}`"));
                    return;
                }
            }
        }
        if let Some(n) = note {
            let sc = self.scope();
            self.note_refs.push(sc);
            self.bank.notes.push(n);
        }
        // one-shot steps are notes of their own, each with the whole
        // envelope, one step time apart (as synth.c plays its arpeggios)
        match steps {
            None => s.layers.push(l),
            Some((time, st)) => {
                for (k, &n) in st.iter().enumerate() {
                    let mut c = l;
                    let m = (n as f32 / 12.0).exp2();
                    let scale = |v: Var| Var {
                        lo: v.lo * m,
                        hi: v.hi * m,
                        ..v
                    };
                    c.pitch = match l.pitch {
                        Pitch::Hz(v) => Pitch::Hz(scale(v)),
                        Pitch::Semis(v) => Pitch::Semis(Var {
                            lo: v.lo + n as f32,
                            hi: v.hi + n as f32,
                            ..v
                        }),
                        Pitch::None if matches!(l.source, Source::Note(_)) => {
                            // a MIDI key is drawn by the note: the step tunes it
                            c.tune.lo += n as f32;
                            c.tune.hi += n as f32;
                            Pitch::None
                        }
                        Pitch::None => Pitch::Hz(Var::fixed(Kind::Freq, 440.0 * m)),
                    };
                    if let Some((Glide::Hz(g), t)) = l.glide {
                        c.glide = Some((Glide::Hz(scale(g)), t));
                    }
                    let d = time * k as f32;
                    c.delay = Var {
                        lo: l.delay.lo + d,
                        hi: l.delay.hi + d,
                        ..l.delay
                    };
                    // modulation pairs with the matching copy of the layer before
                    s.layers.push(c);
                }
            }
        }
    }
}

impl Reader {
    /// The start of `- note INSTR KEY …` (D 12.9): INSTR is an
    /// `instrument`, `GM P` or `DRUMS[.KIT]`, and KEY a note or frequency
    /// (`C5`, `900..1800hz`) or a MIDI key (`38`, `60..64`). Gives the
    /// note, its pitch unless it is a MIDI key, and where the fields start.
    fn note_head(&mut self, name: &str, toks: &[&str]) -> Option<(NoteDef, Pitch, usize)> {
        let at = |i: usize| toks.get(i).copied().unwrap_or("");
        let (from, i) = match at(1) {
            "" => {
                self.err(format!("`{name}`: `note` needs an instrument and a key"));
                return None;
            }
            "GM" => match at(2).parse::<u8>() {
                Ok(p @ 1..=128) => (NoteInstrument::Gm(p), 3),
                _ => {
                    self.err(format!("`{name}`: `note GM P` takes a program 1–128"));
                    return None;
                }
            },
            "DRUMS" => (NoteInstrument::Drums(None), 2),
            d if d.starts_with("DRUMS.") => (
                NoteInstrument::Drums(Some(d["DRUMS.".len()..].to_lowercase())),
                2,
            ),
            n => (NoteInstrument::Named(n.to_string()), 2),
        };
        let text = self.constants.get(at(i)).map_or(at(i), String::as_str);
        let (key, key_to, pitch) = match value::parse(text) {
            Ok(v) if v.kind == Kind::Int && v.lo >= 0.0 && v.hi <= 127.0 => {
                (v.lo as u8, v.hi as u8, Pitch::None)
            }
            Ok(v) if matches!(v.kind, Kind::Note | Kind::Freq) && v.lo > 0.0 => {
                let k = (69.0 + 12.0 * (v.lo / 440.0).log2())
                    .round()
                    .clamp(0.0, 127.0) as u8;
                (k, k, Pitch::Hz(v))
            }
            _ => {
                self.err(format!(
                    "`{name}`: `note` needs a key, a note such as `C5` or a MIDI key 0–127"
                ));
                return None;
            }
        };
        let note = NoteDef {
            from,
            with: vec![],
            instrument: Default::default(),
            to: Default::default(),
            key,
            key_to,
            vel: 100,
            vel_to: 100,
            hold: None,
        };
        Some((note, pitch, i + 1))
    }

    /// Looks up the instruments the `note` layers play.
    fn resolve_notes(&mut self) {
        for k in 0..self.bank.notes.len() {
            let sc = self.note_refs[k].clone();
            let recipe = match self.bank.notes[k].from.clone() {
                NoteInstrument::Named(n) => {
                    let find = |n: &str| self.bank.instruments.iter().find(|i| i.name == n);
                    let found = sc
                        .ns
                        .as_ref()
                        .and_then(|ns| find(&format!("{ns}.{n}")))
                        .or_else(|| find(&n));
                    found
                        .map(|i| i.recipe.clone())
                        .ok_or_else(|| format!("no instrument `{n}`"))
                }
                NoteInstrument::Gm(p) => Ok(Recipe {
                    program: Some(p - 1),
                    ..Recipe::default()
                }),
                NoteInstrument::Drums(kit) => Ok(Recipe {
                    drums: true,
                    keys: kit.into_iter().map(|k| ("kit".to_string(), k)).collect(),
                    ..Recipe::default()
                }),
            };
            let made = recipe.and_then(|r| cook(&r, &self.bank.notes[k].with, sc.line));
            match made {
                Ok((from, to)) => {
                    let n = &mut self.bank.notes[k];
                    (n.instrument, n.to) = (from, to);
                }
                Err(e) => self.mds_error(&sc.file, sc.line, "note", &e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(src: &str) -> Sfx {
        let r = read(src, false);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        r.bank.sfx[0].clone()
    }

    #[test]
    fn header_and_layers() {
        let s = one(
            "constants\n- BUS_SFX 1\n\nsfx SFX.STEP bus BUS_SFX max 2 gap 40ms priority 3\n\
             - noise band 1500..2100hz q 1.4 env 2ms 60ms gain 45%\n\
             - pulse 25% 95hz glide 60hz 40ms env 1ms 40ms gain 5%\n",
        );
        assert_eq!((s.bus, s.max, s.priority), (1, Some(2), 3));
        assert!((s.gap - 0.04).abs() < 1e-6);
        assert_eq!(s.layers.len(), 2);
        let f = s.layers[0].filter.unwrap();
        assert_eq!(
            (f.kind, f.cutoff.lo, f.cutoff.hi, f.q.lo),
            (FilterKind::Band, 1500.0, 2100.0, 1.4)
        );
        assert_eq!(s.layers[1].width.lo, 0.25);
        assert!(
            matches!(s.layers[1].glide, Some((Glide::Hz(v), t)) if v.lo == 60.0 && t.lo == 0.04)
        );
    }

    #[test]
    fn steps_unroll() {
        let s = one("sfx T\n- pulse C5 steps 60ms 0 4 7 12 env 4ms 120ms gain 8%\n");
        assert_eq!(s.layers.len(), 4);
        let Pitch::Hz(p) = s.layers[3].pitch else {
            panic!()
        };
        assert!((p.lo - 1046.5).abs() < 0.1);
        assert!((s.layers[3].delay.lo - 0.18).abs() < 1e-6);
    }

    #[test]
    fn errors() {
        for src in [
            "sfx A\n- sine ring env 1ms 1ms\n",
            "sfx A\n- sine q 2 env 1ms 1ms\n",
            "sfx A\n- sine 440hz\n",
            "sfx A\n- sine glide 2 10ms env 1ms 1ms\n",
            "sfx A bogus 1\n- sine env 1ms 1ms\n",
            "sfx A\n- sine 1.5ms\n",
        ] {
            assert!(!read(src, false).errors.is_empty(), "{src}");
        }
    }

    #[test]
    fn curves() {
        let r = read(
            "namespace A\n\ncurve CURVE.UP length 300ms\n  #\n ##\n###\n\n\
             sfx SFX.X\n- sine 440hz env CURVE.UP\n- saw 110hz low 2khz cutoff CURVE.UP env 1ms 100ms\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let b = &r.bank;
        let c = b.find_curve("A.CURVE.UP").unwrap();
        // the bottom row is 0 %, the top 100 %
        assert_eq!(b.curves[c].points, vec![0.0, 0.5, 1.0]);
        assert_eq!(b.curves[c].length, 0.3);
        assert!((b.curves[c].at(0.075) - 0.25).abs() < 1e-6);
        assert_eq!(b.curves[c].at(9.0), 1.0);
        let s = &b.sfx[b.find("SFX.X").unwrap()];
        assert_eq!(s.layers[0].env, Env::Curve(c));
        assert_eq!(s.layers[1].filter.unwrap().curve, Some(c));
        for (src, want) in [
            ("curve C length 1s\n###\n# #\n", "gap"),
            ("curve C length 1s\n##\n", "at least 2 rows"),
            ("curve C length 1s\n#\n#\n", "columns"),
            ("curve C\n##\n##\n", "length TIME"),
            ("curve C length 1..2s\n##\n##\n", "one time"),
            ("sfx S\n- sine 440hz env CURVE.NONE\n", "no curve"),
            (
                "curve C length 1s\n##\n##\n\nsfx S length 1s\n- sine 440hz low 1khz sweep 2khz 1s cutoff C\n",
                "no `sweep`",
            ),
            ("settings\n- volume_noise 50%\n", "unknown volume"),
            ("settings\n- volume 150%\n", "0..100%"),
            ("bus 1 role drums\n", "`role`"),
        ] {
            let r = read(src, false);
            assert!(
                r.errors.iter().any(|e| e.text.contains(want)),
                "{src}: {:?}",
                r.errors
            );
        }
    }

    #[test]
    fn player_volumes() {
        let r = read(
            "bus 2 role music\nbus 3 role speech\n\n\
             settings\n- volume 80%\n- volume_music 60%\n- speech off\n- language fi\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let b = &r.bank;
        assert_eq!(
            (b.buses[2].role, b.buses[3].role, b.buses[1].role),
            (Role::Music, Role::Speech, Role::Sfx)
        );
        assert_eq!(b.volume, 0.8);
        assert_eq!(b.player, [1.0, 0.6, 1.0, 1.0]);
        assert_eq!(b.speech, Speech::Off);
    }

    #[test]
    fn voices() {
        let r = read(
            "namespace A\n\nbus 3 role speech\n\n\
             voice VOICE.KOKKI pitch 140hz base mies formant 108% rate 115% breath 20%\n\
             voice VOICE.HAAMU base kuiskaus whisper bus 4 gain 70%\n\n\
             settings\n- speech all\n- narrator VOICE.HAAMU\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let b = &r.bank;
        let k = &b.voices[b.find_voice("VOICE.KOKKI").unwrap()];
        assert_eq!(k.name, "A.VOICE.KOKKI");
        // the preset comes first, whatever the fields' order
        assert_eq!((k.voice.f0, k.voice.fscale), (140.0, 1.08));
        assert_eq!((k.voice.speed, k.voice.breath), (1.15, 0.2));
        assert_eq!(b.voice_bus(k), 3);
        let h = &b.voices[b.find_voice(&b.narrator).unwrap()];
        assert!(h.voice.whisper);
        assert_eq!((b.voice_bus(h), h.gain), (4, 0.7));
        assert_eq!(b.speech, Speech::All);
        let r = read("voice V base tenori\nvoice W pitch\nvoice X kuu 3\n", false);
        assert_eq!(r.errors.len(), 3, "{:?}", r.errors);
        assert!(r.errors[0].text.contains("mies, nainen"), "{:?}", r.errors);
    }

    #[test]
    fn ducks_and_echo() {
        let r = read(
            "namespace A\n\nconstants\n- BUS_SFX 1\n- BUS_AMB 4\n\n\
             bus BUS_SFX echo 40%\n\n\
             duck BUS_AMB 2 under BUS_SFX to 60% attack 80ms release 400ms\n\
             duck BUS_SFX under SFX.WIN to 35%\n\n\
             game ADVENTURE\n- seed 4\n- echo 3/8 feedback 50% damp 20%\n\n\
             sfx SFX.WIN\n- sine 440hz env 1ms 1s\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let b = &r.bank;
        assert_eq!(b.buses[1].echo, 0.4);
        assert_eq!(b.ducks.len(), 2);
        assert_eq!(b.ducks[0].targets, 1 << 4 | 1 << 2);
        assert_eq!(b.ducks[0].source, DuckSource::Bus(1));
        assert!((b.ducks[0].to - 0.6).abs() < 1e-6 && (b.ducks[0].attack - 0.08).abs() < 1e-6);
        assert_eq!(
            b.ducks[1].source,
            DuckSource::Sfx(b.find("SFX.WIN").unwrap())
        );
        assert_eq!((b.ducks[1].attack, b.ducks[1].release), (0.05, 0.3));
        assert_eq!(b.echo.time, EchoTime::Note(3, 8));
        assert_eq!((b.echo.feedback, b.echo.damp), (0.5, 0.2));
        assert!((b.echo.seconds(120.0) - 0.75).abs() < 1e-6);
        for (src, want) in [
            ("duck 1 under 1 to 50%", "itself"),
            ("duck 1 under 2", "needs `to"),
            ("duck 1 under 2 to 150%", "0..100%"),
            ("duck under 2 to 50%", "the buses"),
            ("duck 1 under SONG.X to 50%", "no such sound"),
            ("duck 1 under 2 to 40..60%", "not ranges"),
            ("game G\n- echo 3/7", "N/D"),
            ("game G\n- echo 3s", "1ms..2s"),
            ("game G\n- echo 200ms feedback 99%", "at most 95%"),
        ] {
            let r = read(src, false);
            assert!(
                r.errors.iter().any(|e| e.text.contains(want)),
                "{src}: {:?}",
                r.errors
            );
        }
    }

    #[test]
    fn rooms_and_events() {
        let r = read(
            "namespace A\n\nroom ROOM.CAVE reverb 80% size 70% damp 30% predelay 20ms\n\n\
             sfx AMB.CAVE loop\n- noise low 300hz gain 30%\n\nevents:\n- SFX.DRIP every 2s..9s pan -80..80%\n\n\
             - SFX.DRIP every 5s gain 50%\n\nsfx SFX.DRIP\n- sine 900hz env 4ms 120ms\n",
            false,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let room = &r.bank.rooms[r.bank.find_room("ROOM.CAVE").unwrap()];
        assert_eq!(
            (room.reverb, room.size, room.damp, room.predelay),
            (0.8, 0.7, 0.3, 0.02)
        );
        let amb = &r.bank.sfx[r.bank.find("AMB.CAVE").unwrap()];
        assert_eq!(amb.events.len(), 2);
        assert_eq!(amb.events[0].sfx, r.bank.find("SFX.DRIP").unwrap());
        assert_eq!((amb.events[0].every.lo, amb.events[0].every.hi), (2.0, 9.0));
        assert_eq!(amb.events[1].gain.unwrap().lo, 0.5);
        for src in [
            "sfx A\n- sine env 1ms 1ms\nevents:\n- B every 1s\n\nsfx B\n- sine env 1ms 1ms\n",
            "sfx A loop\n- sine\nevents:\n- NOPE every 1s\n",
            "sfx A loop\n- sine\nevents:\n- B every 0s\n\nsfx B\n- sine env 1ms 1ms\n",
            "room R size 1..2%\n",
        ] {
            assert!(!read(src, false).errors.is_empty(), "{src}");
        }
    }

    #[test]
    fn markdown_and_namespace() {
        let r = read(
            "# Otsikko\n\n```\nnamespace AALTOLA\n\nsfx SFX.KEY\n- pulse A5 env 4ms 150ms\n```\n",
            true,
        );
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.bank.sfx[0].name, "AALTOLA.SFX.KEY");
        assert_eq!(r.bank.find("SFX.KEY"), Some(0));
    }
}
