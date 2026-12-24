//! The JavaScript side's calls (`wasm-bindgen`): the page names its keys
//! and mouse buttons and reads the pads (`Pads`), and the worker plays a
//! `WebGame`.

use std::time::Duration;

use js_sys::{Object, Reflect};
use rlml_app::events::Event;
use termplate_core::keys::parse_binding;
use wasm_bindgen::prelude::*;

use crate::game::Game;

/// The binding name of a `keydown` (`k`, `K`, `ctrl+q`, `space`, `up`),
/// or `undefined` for a key the terminal has no name for.
#[wasm_bindgen]
pub fn key_binding(key: &str, code: &str, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    crate::keys::binding(key, code, ctrl, alt, shift).map(|b| b.name())
}

/// The binding name of a `mousedown` (`click`, `shift+rclick`), or
/// `undefined` for a button without one.
#[wasm_bindgen]
pub fn mouse_binding(button: i32, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    crate::keys::mouse(button, ctrl, alt, shift).map(|b| b.name())
}

/// The binding name of one wheel step (`wheel.up`, `wheel.down`).
#[wasm_bindgen]
pub fn wheel_binding(up: bool, ctrl: bool, alt: bool, shift: bool) -> String {
    crate::keys::wheel(up, ctrl, alt, shift).name()
}

/// The pads on the page, through gilrs and the Gamepad API (`pads.rs`).
/// Without pad support the page plays from the keyboard and mouse.
#[wasm_bindgen]
pub struct Pads {
    gilrs: Option<gilrs::Gilrs>,
    first: Vec<String>,
}

#[wasm_bindgen]
impl Pads {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Pads {
        let gilrs = gilrs::Gilrs::new().ok();
        let first = gilrs
            .iter()
            .flat_map(|g| g.gamepads())
            .map(|(id, _)| crate::pads::encode(usize::from(id), &rlml_app::pad::Raw::Connected))
            .collect();
        Pads { gilrs, first }
    }

    /// The raw events since the last poll, as words; once a frame.
    pub fn poll(&mut self) -> Vec<String> {
        let mut out = std::mem::take(&mut self.first);
        if let Some(g) = &mut self.gilrs {
            while let Some(ev) = g.next_event() {
                if let Some(raw) = rlml_app::pad::from_gilrs(ev.event) {
                    out.push(crate::pads::encode(usize::from(ev.id), &raw));
                }
            }
        }
        out
    }
}

impl Default for Pads {
    fn default() -> Self {
        Pads::new()
    }
}

fn ms(t: f64) -> Duration {
    Duration::from_secs_f64(t.max(0.0) / 1000.0)
}

fn err(e: String) -> JsValue {
    JsValue::from_str(&e)
}

/// `bundle[field]` as (path, text) pairs.
fn tree(bundle: &JsValue, field: &str) -> Result<Vec<(String, String)>, JsValue> {
    let obj = Reflect::get(bundle, &JsValue::from_str(field))?;
    if !obj.is_object() {
        return Err(err(format!("game.json: `{field}` is missing")));
    }
    let mut out = Vec::new();
    for pair in Object::entries(obj.unchecked_ref::<Object>()) {
        let pair: js_sys::Array = pair.unchecked_into();
        let (path, text) = (pair.get(0).as_string(), pair.get(1).as_string());
        match (path, text) {
            (Some(p), Some(t)) => out.push((p, t)),
            _ => {
                return Err(err(format!(
                    "game.json: `{field}` holds a file that is no text"
                )));
            }
        }
    }
    Ok(out)
}

/// The bundle's sound files (`blobs`, base64), if it has any.
fn blobs(bundle: &JsValue) -> Result<crate::bundle::Blobs, String> {
    let mut out = crate::bundle::Blobs::new();
    let Ok(obj) = Reflect::get(bundle, &JsValue::from_str("blobs")) else {
        return Ok(out);
    };
    if !obj.is_object() {
        return Ok(out);
    }
    for pair in Object::entries(obj.unchecked_ref::<Object>()) {
        let pair: js_sys::Array = pair.unchecked_into();
        if let (Some(p), Some(t)) = (pair.get(0).as_string(), pair.get(1).as_string()) {
            let data = crate::bundle::base64(&t).map_err(|e| format!("game.json: `{p}`: {e}"))?;
            out.insert(p, data);
        }
    }
    Ok(out)
}

#[wasm_bindgen]
pub struct WebGame {
    g: Game,
    sound_error: Option<String>,
}

#[wasm_bindgen]
impl WebGame {
    /// Loads and checks the bundle (`game.json` parsed) and starts a game
    /// in a window of `cols`×`rows` cells. Load and check errors are
    /// thrown, one a line.
    #[wasm_bindgen(constructor)]
    pub fn new(bundle: JsValue, seed: u32, cols: usize, rows: usize) -> Result<WebGame, JsValue> {
        let main = Reflect::get(&bundle, &JsValue::from_str("main"))?
            .as_string()
            .unwrap_or_else(|| "game.rlml".into());
        let files = crate::bundle::files(tree(&bundle, "game")?, tree(&bundle, "engine")?);
        let m = crate::bundle::load(&files, &main).map_err(err)?;
        // the app borrows the model, and a wasm-bindgen class carries no
        // borrow: the model lives as long as the page
        let m = Box::leak(Box::new(m));
        let mut g = Game::new(m, seed as u64, (cols, rows)).map_err(err)?;
        // the page tells when a button goes up, so held buttons repeat
        g.app.releases = true;
        // and when a key goes up, which ends a held latch
        g.app.key_releases = true;
        // the sounds: a game whose sounds do not read plays silently, and
        // the worker tells why on the console
        let mut sound_error = None;
        match blobs(&bundle).and_then(|b| crate::bundle::sound(m, &files, b)) {
            Ok(bank) => g.set_sound(bank),
            Err(e) => sound_error = Some(e),
        }
        Ok(WebGame { g, sound_error })
    }

    /// Why the game plays silently, if its sounds did not read.
    pub fn sound_error(&self) -> Option<String> {
        self.sound_error.clone()
    }

    /// Whether the game has sounds for the page to play.
    pub fn has_sound(&self) -> bool {
        self.g.has_sound()
    }

    /// The next `frames` of sound, interleaved stereo at 44.1 kHz.
    pub fn render(&mut self, frames: usize) -> Vec<f32> {
        self.g.render(frames)
    }

    /// The song whose singing waits to be rendered (`Singer`).
    pub fn wants_singing(&self) -> Option<usize> {
        self.g.wants_singing()
    }

    /// The song's next singing from `Singer::next`.
    pub fn feed_singing(&self, song: usize, values: &[f32], done: bool) {
        self.g.feed_singing(song, values, done);
    }

    /// Does someone in the game speak?
    pub fn speaks(&self) -> bool {
        self.g.speaks()
    }

    /// The next line to render as `[id, voice, text]`, or nothing.
    pub fn next_line(&self) -> Option<js_sys::Array> {
        let a = self.g.next_line()?;
        Some(js_sys::Array::of3(
            &JsValue::from_f64(a.id as f64),
            &JsValue::from_str(&a.voice),
            &JsValue::from_str(&a.text),
        ))
    }

    /// A line's samples from `Singer::line`.
    pub fn feed_line(&self, id: u32, samples: &[f32]) {
        self.g.feed_line(id, samples);
    }

    /// Renders the waiting lines here, without another worker; `true` if
    /// there were any.
    pub fn speak_here(&self) -> bool {
        self.g.speak_here()
    }

    /// Renders a phrase of the singing here, without another worker.
    pub fn sing_here(&self) {
        self.g.sing_here();
    }

    /// The scene's field that waits for typing: `text`, `number`, or
    /// empty without one (RS 9.7). The page opens the phone's keyboard
    /// for it.
    pub fn field(&self) -> String {
        self.g.field().into()
    }

    /// A key by its binding name, for the next step. The browser's own
    /// repeats are dropped at a pace, where a held latch repeats instead.
    pub fn key(&mut self, name: &str, repeat: bool) {
        if repeat && self.g.app.paced() {
            return;
        }
        if let Ok(b) = parse_binding(name) {
            self.g.push(Event::Key(b));
        }
    }

    /// A key went up, by its binding name.
    pub fn key_up(&mut self, name: &str) {
        if let Ok(b) = parse_binding(name) {
            self.g.push(Event::KeyRelease(b));
        }
    }

    /// A mouse button or wheel by its binding name at cell (x, y).
    pub fn press(&mut self, name: &str, x: usize, y: usize) {
        if let Ok(binding) = parse_binding(name) {
            self.g.push(Event::Press { binding, x, y });
        }
    }

    /// The pointer moved to cell (x, y).
    pub fn pointer(&mut self, x: usize, y: usize) {
        self.g.push(Event::Move { x, y });
    }

    /// The window's new size in cells and in pixels, which tell portrait
    /// from landscape (D 11.1); the next frame is whole.
    pub fn resize(&mut self, cols: usize, rows: usize, px_width: usize, px_height: usize) {
        self.g.app.pixels = Some((px_width, px_height));
        self.g.push(Event::Resize(cols, rows));
    }

    /// Whether a window of `cols`×`rows` cells and `px_width`×`px_height`
    /// pixels holds the layout it would choose; the page shrinks its font
    /// until it does.
    pub fn fits(&self, cols: usize, rows: usize, px_width: usize, px_height: usize) -> bool {
        self.g.app.fits(cols, rows, (px_width, px_height))
    }

    /// The page was hidden or shown: a hidden page's clock stands, so the
    /// game's hurry does not run out in a tab the player cannot see.
    pub fn hidden(&mut self, hidden: bool) {
        self.g.app.hidden = hidden;
    }

    /// The mouse button or the finger went up.
    pub fn release(&mut self) {
        self.g.push(Event::Release);
    }

    /// A pad's raw event as `Pads::poll` gives it.
    pub fn pad(&mut self, words: &str) {
        if let Some((id, raw)) = crate::pads::decode(words) {
            self.g.push(Event::Pad(id, raw));
        }
    }

    pub fn has_events(&self) -> bool {
        self.g.has_events()
    }

    /// The events since the last step; `now` in ms.
    pub fn input(&mut self, now: f64) -> Result<(), JsValue> {
        self.g.input(ms(now)).map_err(err)
    }

    pub fn tick(&mut self, now: f64) -> Result<(), JsValue> {
        self.g.tick(ms(now)).map_err(err)
    }

    /// The next in-between frame's changed cells (`cells.rs`).
    pub fn next_frame(&mut self) -> Option<Vec<u32>> {
        self.g.next_frame()
    }

    /// Now's changed cells (`cells.rs`).
    pub fn draw(&mut self) -> Vec<u32> {
        self.g.draw()
    }

    pub fn quit(&self) -> bool {
        self.g.quit()
    }

    pub fn restart(&mut self) -> Result<(), JsValue> {
        self.g.restart().map_err(err)
    }

    pub fn wait_ms(&self) -> f64 {
        self.g.wait().as_secs_f64() * 1000.0
    }

    pub fn frame_ms(&self) -> f64 {
        self.g.frame_time().as_secs_f64() * 1000.0
    }

    pub fn bound_keys(&self) -> Vec<String> {
        self.g.bound_keys().into_iter().collect()
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.g.log_lines()
    }

    /// The game's name, for its data folder in OPFS.
    pub fn game_name(&self) -> String {
        self.g.name()
    }

    /// The data folder's files as `[path, text]` pairs (`store.rs`).
    pub fn storage(&mut self, files: js_sys::Array) -> Result<(), JsValue> {
        let mut out = Vec::new();
        for pair in files.iter() {
            let pair: js_sys::Array = pair.unchecked_into();
            if let (Some(p), Some(t)) = (pair.get(0).as_string(), pair.get(1).as_string()) {
                out.push((p, t));
            }
        }
        self.g.storage(out).map_err(err)
    }

    /// What changed in the data folder since the last call: `[path, text]`
    /// to write, `[path, null]` to remove.
    pub fn store_changes(&mut self) -> js_sys::Array {
        self.g
            .store_changes()
            .into_iter()
            .map(|(p, t)| {
                let text = t.map_or(JsValue::NULL, |t| JsValue::from_str(&t));
                js_sys::Array::of2(&JsValue::from_str(&p), &text)
            })
            .map(JsValue::from)
            .collect()
    }
}

/// Renders the songs' singing and the speakers' lines in workers of their
/// own (singer.js).
#[wasm_bindgen]
pub struct Singer {
    s: crate::game::Singer,
    done: bool,
}

#[wasm_bindgen]
impl Singer {
    /// The same bundle as the game's: its songs have the same numbers.
    #[wasm_bindgen(constructor)]
    pub fn new(bundle: JsValue) -> Result<Singer, JsValue> {
        let main = Reflect::get(&bundle, &JsValue::from_str("main"))?
            .as_string()
            .unwrap_or_else(|| "game.rlml".into());
        let files = crate::bundle::files(tree(&bundle, "game")?, tree(&bundle, "engine")?);
        let m = crate::bundle::load(&files, &main).map_err(err)?;
        let bank = blobs(&bundle)
            .and_then(|b| crate::bundle::sound(&m, &files, b))
            .map_err(err)?;
        Ok(Singer {
            s: crate::game::Singer::new(bank),
            done: false,
        })
    }

    /// A line's samples in the voice of that name.
    pub fn line(&self, voice: &str, text: &str) -> Vec<f32> {
        self.s.line(voice, text)
    }

    /// The song's next samples; `done` tells whether they were the last.
    pub fn next(&mut self, song: usize) -> Vec<f32> {
        let (values, done) = self.s.next(song);
        self.done = done;
        values
    }

    pub fn done(&self) -> bool {
        self.done
    }
}

// ---- map editing for Kartografi (RLML-kartografi.md K10) ----

/// The bundle's game maps and load report as JSON:
/// `{"maps": [{name, kind, file, first, last, width, height}], "diagnostics": [...]}`.
#[wasm_bindgen]
pub fn carto_project(bundle: JsValue) -> Result<String, JsValue> {
    let (files, main) = carto_files(&bundle)?;
    Ok(crate::carto::project(&files, &main))
}

/// The bundle's load and check report as JSON: `[{level, file, line, message}]`.
#[wasm_bindgen]
pub fn carto_check(bundle: JsValue) -> Result<String, JsValue> {
    let (files, main) = carto_files(&bundle)?;
    Ok(crate::carto::check(&files, &main))
}

/// The block of map `name` in a file's text.
#[wasm_bindgen]
pub fn carto_map_text(file: &str, src: &str, name: &str) -> Result<String, JsValue> {
    rlml_core::carto::map_text(file, src, name).map_err(err)
}

/// The file's text with the block of map `name` replaced by `text`; the
/// rest of the file stays as it was.
#[wasm_bindgen]
pub fn carto_patch_map(file: &str, src: &str, name: &str, text: &str) -> Result<String, JsValue> {
    rlml_core::carto::patch_map(file, src, name, text).map_err(err)
}

/// The game's generators and their knobs as JSON (RLML-kartografi.md
/// step 3b).
#[wasm_bindgen]
pub fn carto_generators(bundle: JsValue) -> Result<String, JsValue> {
    let (files, main) = carto_files(&bundle)?;
    Ok(crate::carto::generators(&files, &main))
}

/// Generates a generator or a map alone: `args` is an object of parameter
/// texts (`{"wet": "70%"}`), `show` an array of local names. JSON as
/// `rlml gen --json`.
#[wasm_bindgen]
pub fn carto_generate(
    bundle: JsValue,
    name: &str,
    args: JsValue,
    seed: u32,
    show: js_sys::Array,
) -> Result<String, JsValue> {
    let (files, main) = carto_files(&bundle)?;
    let mut pairs = vec![];
    if args.is_object() {
        let obj: &js_sys::Object = args.unchecked_ref();
        for k in js_sys::Object::keys(obj).iter() {
            if let Some(k) = k.as_string() {
                let v = Reflect::get(&args, &JsValue::from_str(&k))?;
                let v = v
                    .as_string()
                    .or_else(|| v.as_f64().map(|n| n.to_string()))
                    .unwrap_or_default();
                pairs.push((k, v));
            }
        }
    }
    let show: Vec<String> = show.iter().filter_map(|v| v.as_string()).collect();
    Ok(crate::carto::generate(
        &files,
        &main,
        name,
        &pairs,
        seed as u64,
        &show,
    ))
}

fn carto_files(bundle: &JsValue) -> Result<(rlml_core::load::MemFiles, String), JsValue> {
    let main = Reflect::get(bundle, &JsValue::from_str("main"))?
        .as_string()
        .unwrap_or_else(|| "game.rlml".into());
    let files = crate::bundle::files(tree(bundle, "game")?, tree(bundle, "engine")?);
    Ok((files, main))
}
