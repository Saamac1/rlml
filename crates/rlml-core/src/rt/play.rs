//! A game session without a screen: keys from the `keys` contexts
//! (D 11.3), turns from the scheduler and a text frame after each of the
//! player's turns. Same seed and keys, same transcript.

use super::input::{InputLog, Replay};
use super::menu::{ItemAction, Layer, Menu, Menus};
use super::run::{Runner, Status};
use super::value::{CommandValue, Value};
use super::world::{RtResult, World};
use crate::model::{Kind, Model};
use crate::names;

/// What a key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A command by full name.
    Command(String),
    /// `open MENU` (D 11.2).
    Open(String),
    /// An engine action such as `pass` (M 9.1).
    Engine(String),
}

pub struct Session<'m> {
    pub r: Runner<'m>,
    pub lang: String,
    keys: Vec<(String, Action)>,
    log_seen: usize,
    /// Open menus: a key `open MENU`'s or the one a scene's `open` waits
    /// for (`scene_menu`). Items are chosen by number from 1.
    menus: Menus,
    scene_menu: bool,
}

/// The game's keys: its base context and `ALWAYS` (D 11.3), a later row
/// winning.
pub fn keymap(m: &Model) -> Vec<(String, Action)> {
    let game = m.named_game();
    let ns = game.and_then(|g| g.namespace.as_deref());
    let base = game
        .and_then(|g| g.items.iter().find(|i| i.key() == "keys"))
        .and_then(|i| i.word(1))
        .map(String::from);
    let mut out = Vec::new();
    for ctx in ["ALWAYS".to_string()].into_iter().chain(base) {
        let Some(full) = names::candidates(ns, &ctx)
            .into_iter()
            .find(|c| m.contexts.contains_key(c))
        else {
            continue;
        };
        for b in &m.contexts[&full] {
            if b.kind != "keys" {
                continue;
            }
            for item in &b.items {
                let (_, row) = item.marker();
                let (action, n) = match row.key() {
                    "open" => (Action::Open(row.word(1).unwrap_or("").to_string()), 2),
                    w if names::is_vocabulary(w) => (Action::Engine(w.to_string()), 1),
                    w => match m.resolve_kind(row.namespace.as_deref(), w, &[Kind::Command]) {
                        Ok(d) => (Action::Command(d.full.clone()), 1),
                        Err(_) => continue,
                    },
                };
                for k in row.tokens.iter().skip(n) {
                    out.retain(|(key, _): &(String, Action)| key != &k.text);
                    out.push((k.text.clone(), action.clone()));
                }
            }
        }
    }
    out
}

impl<'m> Session<'m> {
    /// A new game with `seed`, run to the player's first turn.
    pub fn start(m: &'m Model, seed: u64) -> RtResult<Session<'m>> {
        Self::start_choice(m, seed, None)
    }

    /// `start` as from the `title` menu's item `choice` (`game.choice`,
    /// D 3.3): a session has no screen for the menu.
    pub fn start_choice(m: &'m Model, seed: u64, choice: Option<&str>) -> RtResult<Session<'m>> {
        let mut w = World::new_game(m, seed)?;
        w.s.game.choice = choice.map(str::to_string);
        w.begin()?;
        let lang = m
            .settings()
            .get("language")
            .map(|i| i.rest(1).to_string())
            .unwrap_or_default();
        let mut s = Session {
            r: Runner::new(w),
            lang,
            keys: keymap(m),
            log_seen: 0,
            menus: Menus::default(),
            scene_menu: false,
        };
        s.r.run(0)?;
        Ok(s)
    }

    pub fn action(&self, key: &str) -> Option<&Action> {
        self.keys.iter().find(|(k, _)| k == key).map(|(_, a)| a)
    }

    /// The frame: turn, time, the player's HP, the active map and the new
    /// log lines.
    pub fn frame(&mut self) -> String {
        frame(&mut self.r.w, &self.lang, &mut self.log_seen)
    }
}

/// A frame of `w` (see [`Session::frame`]); `log_seen` counts the log
/// lines already shown.
pub fn frame(w: &mut World, lang: &str, log_seen: &mut usize) -> String {
    let mut out = format!("turn {}  time {}", w.s.game.turn(), w.s.game.time);
    if let Some(p) = w.s.player {
        let hp =
            w.m.resolve(None, "HP")
                .ok()
                .map(|d| d.full.clone())
                .and_then(|hp| w.s.get(p).get(&hp).cloned());
        if let Some(hp) = hp {
            let now = hp.get("now").and_then(Value::as_number).unwrap_or(0);
            let max = hp.get("max").and_then(Value::as_number).unwrap_or(0);
            out.push_str(&format!("  HP {now}/{max}"));
        }
        if !w.s.get(p).alive {
            out.push_str("  (dead)");
        }
    }
    out.push('\n');
    if let Some(map) = w.s.area_map() {
        out.push_str(&format!("[{}]\n", w.s.maps[map].name));
        for row in w.render(map) {
            out.push_str(&row);
            out.push('\n');
        }
    }
    let lines: Vec<String> = w.log[*log_seen..]
        .iter()
        .map(|l| w.text(lang, &l.key, &l.args))
        .collect();
    *log_seen = w.log.len();
    for l in lines {
        out.push_str(&format!("  · {l}\n"));
    }
    out
}

impl<'m> Session<'m> {
    /// Presses a key on the player's turn and runs to the next one. Returns
    /// a note for the transcript.
    pub fn press(&mut self, key: &str) -> RtResult<String> {
        let mut note = if self.menus.is_open() {
            self.menu_key(key)?
        } else {
            self.press_game(key)?
        };
        // the menu a scene's `open` waits for shows as a layer (RS 9.7)
        if !self.menus.is_open()
            && let Some(super::world::Pause::Open { name, .. }) = self.r.scene_pause().cloned()
            && let Some(menu) = Menu::read(self.r.w.m, &name)
        {
            let layer = Layer::open(&mut self.r.w, menu);
            self.menus.layers.push(layer);
            self.scene_menu = true;
        }
        if self.menus.is_open() && !note.contains("| menu ") {
            note.push_str(&format!(" | {}", self.menu_note()));
        }
        Ok(note)
    }

    /// The top menu's rows as a note: `menu NAME: 1 ITEM, 2 ITEM (dim)`.
    fn menu_note(&mut self) -> String {
        let Some(l) = self.menus.top() else {
            return String::new();
        };
        let rows: Vec<String> = l
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let key = &l.menu.items[r.item].key;
                let dim = if r.enabled { "" } else { " (dim)" };
                format!("{} {key}{dim}", i + 1)
            })
            .collect();
        format!("menu {}: {}", l.menu.full, rows.join(", "))
    }

    /// A key while a menu is open: a number chooses a row, `esc` goes
    /// back and `enter` closes (D 11.2).
    fn menu_key(&mut self, key: &str) -> RtResult<String> {
        match key {
            "esc" => {
                self.menus.back();
                return self.menus_left("back");
            }
            "enter" => {
                self.menus.close();
                return self.menus_left("close");
            }
            _ => {}
        }
        let Some(layer) = self.menus.top() else {
            return Ok(String::new());
        };
        let Some(row) = key
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| layer.rows.get(i).copied())
        else {
            return Ok(format!("(a menu is open: `{key}` does nothing)"));
        };
        let item = layer.menu.items[row.item].clone();
        if !row.enabled {
            return Ok(format!("({} cannot be chosen)", item.key));
        }
        match item.action {
            ItemAction::Command(c) => {
                // a command closes the menus first, as on the screen, and
                // runs before the scene that opened the menu goes on
                self.menus.close();
                if self.menus.is_open() {
                    return self.menus_left("close");
                }
                let done = self.command(&c)?;
                self.menus_left("close")?;
                Ok(format!("menu.choose {}: {done}", item.key))
            }
            ItemAction::Open { menu, stack } => {
                self.menus.open(&mut self.r.w, &menu, stack);
                Ok(format!("menu.choose {}", item.key))
            }
            ItemAction::Engine(a) if a == "back" => {
                self.menus.back();
                self.menus_left("back")
            }
            ItemAction::Engine(a) if a == "close" || a == "resume" => {
                self.menus.close();
                self.menus_left("close")
            }
            ItemAction::Engine(a) => Ok(format!(
                "({}: `{a}` is not supported without a screen)",
                item.key
            )),
            _ => Ok(format!("({}: not supported without a screen)", item.key)),
        }
    }

    /// After `back` or `close`: when the scene's menu closed, the scene
    /// goes on (`scene.close`).
    fn menus_left(&mut self, what: &str) -> RtResult<String> {
        if self.scene_menu && !self.menus.is_open() {
            self.scene_menu = false;
            self.r.scene_closed()?;
            self.r.run(0)?;
            return Ok("scene.close".into());
        }
        if self.menus.is_open() {
            return Ok(format!("menu.{what} | {}", self.menu_note()));
        }
        Ok(format!("menu.{what}"))
    }

    /// The player's command `c`: on the player's turn, or an `anytime`
    /// command without it (RS 7.1); without a turn any other command lets
    /// a round go by (M 6.1.2).
    fn command(&mut self, c: &str) -> RtResult<String> {
        let cmd = CommandValue {
            name: c.to_string(),
            args: vec![],
        };
        let player = self.r.w.s.player.filter(|&p| self.r.w.s.get(p).alive);
        if self.r.w.is_anytime(c)
            && let Some(n) = player.and_then(|p| self.r.w.s.seat_of(p))
        {
            let ok = self.r.anytime(n, &cmd)?;
            self.r.run(0)?;
            return Ok(if ok {
                c.to_string()
            } else {
                format!("{c} failed")
            });
        }
        if player.is_none() || self.r.awaiting().is_none() {
            // without a player's turn the world goes on, a round a key (M 6.1.2)
            self.r.run(1)?;
            return Ok(if player.is_none() {
                "(no player: a round goes by)".into()
            } else {
                "(no turn: a round goes by)".into()
            });
        }
        let ok = self.r.player(&cmd)?;
        match self.r.run(0)? {
            Status::Input | Status::Scene => {}
            // a dead player: the world goes on at the `round` pace for a round
            Status::NoPlayer { .. } => {
                self.r.run(1)?;
            }
        }
        Ok(if ok {
            c.to_string()
        } else {
            format!("{c} failed")
        })
    }

    fn press_game(&mut self, key: &str) -> RtResult<String> {
        // a scene takes the engine's SCENE keys (M 8): `enter` or `space`
        // confirms, `tab` skips, `r` starts it again and `backspace` rewinds
        if self.r.in_scene() {
            use super::world::Pause;
            // a choice takes its visible items by number, from 1
            if let Some(Pause::Choice { items, .. }) = self.r.scene_pause().cloned()
                && let Some(i) = key.parse::<usize>().ok().filter(|i| *i >= 1)
                && let Some(item) = items.get(i - 1)
            {
                let ok = self.r.scene_choose(&item.name)?;
                self.r.run(0)?;
                return Ok(if ok {
                    format!("scene.choose {}", item.name)
                } else {
                    format!("({} cannot be chosen)", item.name)
                });
            }
            // `enter` cancels a field and closes what `open` waits for
            if matches!(self.r.scene_pause(), Some(Pause::Ask { .. })) && key == "enter" {
                self.r.scene_answer(Value::None)?;
                self.r.run(0)?;
                return Ok("scene.answer none".into());
            }
            if matches!(self.r.scene_pause(), Some(Pause::Open { .. })) && key == "enter" {
                self.menus.clear();
                self.scene_menu = false;
                self.r.scene_closed()?;
                self.r.run(0)?;
                return Ok("scene.close".into());
            }
            let note = match key {
                "enter" | "space" => {
                    self.r.scene_confirm()?;
                    "scene.confirm"
                }
                "tab" => {
                    self.r.scene_skip()?;
                    "skip"
                }
                "r" => {
                    self.r.scene_restart()?;
                    "restart"
                }
                "backspace" => {
                    self.r.scene_rewind()?;
                    "rewind"
                }
                _ => return Ok(format!("(a scene waits: `{key}` does nothing)")),
            };
            self.r.run(0)?;
            return Ok(note.into());
        }
        let player_alive = self.r.w.s.player.is_some_and(|p| self.r.w.s.get(p).alive);
        let note = match self.action(key).cloned() {
            None => return Ok(format!("(key `{key}` is not bound)")),
            Some(Action::Open(menu)) => {
                if !self.menus.open(&mut self.r.w, &menu, false) {
                    return Ok(format!("({menu} is not a menu)"));
                }
                return Ok(format!("open {menu}"));
            }
            Some(Action::Engine(a)) if a == "pass" => {
                // without a player's turn, `pass` runs the next round (M 6.1.2)
                if !player_alive {
                    self.r.run(1)?;
                }
                "pass".to_string()
            }
            Some(Action::Engine(a)) => return Ok(format!("({a}: not supported yet)")),
            Some(Action::Command(c)) => return self.command(&c),
        };
        match self.r.run(0)? {
            Status::Input | Status::Scene => {}
            // a dead player: the world goes on at the `round` pace for a round
            Status::NoPlayer { .. } => {
                self.r.run(1)?;
            }
        }
        Ok(note)
    }
}

/// Plays keys from a new game and gives the whole transcript.
pub fn transcript(m: &Model, seed: u64, keys: &[&str]) -> RtResult<String> {
    Ok(transcript_and_log(m, seed, keys)?.0)
}

/// `transcript` of a game started by the `title` menu's item `choice`.
pub fn transcript_choice(
    m: &Model,
    seed: u64,
    choice: Option<&str>,
    keys: &[&str],
) -> RtResult<String> {
    Ok(transcript_with(m, seed, choice, keys, &[])?.0)
}

/// `transcript` and the session's input log (M 4.4).
pub fn transcript_and_log(m: &Model, seed: u64, keys: &[&str]) -> RtResult<(String, InputLog)> {
    transcript_with(m, seed, None, keys, &[])
}

/// `transcript_and_log` with breakpoints (M 5.7): each stop from the first
/// key on is a line before the key's frame, and the game goes on.
pub fn transcript_with(
    m: &Model,
    seed: u64,
    choice: Option<&str>,
    keys: &[&str],
    breaks: &[String],
) -> RtResult<(String, InputLog)> {
    let mut s = Session::start_choice(m, seed, choice)?;
    let mut stops = None;
    if !breaks.is_empty() {
        let (hook, lines) = super::debug::printer();
        let mut d = super::debug::Debugger::new(hook);
        for b in breaks {
            d.add(m, b)?;
        }
        s.r.w.debug = Some(d.shared());
        stops = Some(lines);
    }
    let mut out = format!("seed {seed}\n");
    out.push_str(&s.frame());
    for k in keys {
        let note = s.press(k)?;
        out.push_str(&format!("\n> {k}  {note}\n"));
        if let Some(lines) = &stops
            && let Ok(mut l) = lines.lock()
        {
            for line in l.drain(..) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out.push_str(&s.frame());
    }
    Ok((out, s.r.input_log()))
}

/// Replays an input log and gives a transcript: the first frame, then each
/// row and the frame after it (M 4.4).
pub fn replay_transcript(m: &Model, log: &InputLog) -> RtResult<String> {
    let lang = m
        .settings()
        .get("language")
        .map(|i| i.rest(1).to_string())
        .unwrap_or_default();
    let mut rp = Replay::start(m, log)?;
    let mut seen = 0;
    let mut out = format!("seed {}\n", log.seed);
    out.push_str(&frame(&mut rp.r.w, &lang, &mut seen));
    loop {
        let before = rp.r.w.s.game.time;
        let Some(row) = rp.step()? else { break };
        // the end shows only when the world went on to it
        if row.act == super::input::Act::End && rp.r.w.s.game.time == before {
            continue;
        }
        out.push_str(&format!("\n> {row}\n"));
        out.push_str(&frame(&mut rp.r.w, &lang, &mut seen));
    }
    Ok(out)
}
