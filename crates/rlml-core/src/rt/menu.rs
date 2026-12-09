//! Menus (D 11.2, M 7.5): a menu's items and actions and the stack of
//! open layers, for every front end. The window is drawn by the front
//! end.
//!
//! * An item without an action runs the command of its name or the engine
//!   action of its name in lower case (`- RESUME` → `resume`).
//! * `hide when` and `disabled when` are evaluated once, when the menu
//!   opens; a disabled item shows dim and cannot be chosen.
//! * `open NAME` returns to a layer already open, closing those above;
//!   `open NAME stack` always adds a layer.
//! * `back` and `close` do not close a `final` menu.
//! * The title, body and item texts are `<MENU>.TITLE`, `<MENU>.TEXT` and
//!   `<MENU>.<ITEM>`. List menus are not here yet.

use crate::model::{Kind, Model};
use crate::names;
use crate::rs::ast::Expr;
use crate::rt::eval::{BodyKind, Env};
use crate::rt::value::Value;
use crate::rt::world::World;
use crate::syntax::RawItem;

/// What choosing an item does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemAction {
    /// A command by full name.
    Command(String),
    /// An engine action: `resume`, `quit`, `new_game`, `exit`, `back`,
    /// `close`, … (M 9.1).
    Engine(String),
    /// `open MENU [stack]`.
    Open { menu: String, stack: bool },
    /// `read LOG` (D 11.4).
    Read(String),
    /// `tab NAME`: the tab whose content is NAME (D 11.1).
    Tab(String),
    /// `hold PANEL`: a button shows the panel over the window while it
    /// is held (D 11.5).
    Hold(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The item's text key under the menu (`RESUME`).
    pub key: String,
    pub action: ItemAction,
    pub hide: Option<Expr>,
    pub disabled: Option<Expr>,
    /// A text of its own instead of `<MENU>.<ITEM>`: the verb coin's rows.
    pub label: Option<String>,
}

/// A `menu` block read for play.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub full: String,
    pub ns: Option<String>,
    /// The key context, `MENU` by default (D 11.2).
    pub context: String,
    pub is_final: bool,
    /// `size LxK`; `*` or none fits the content.
    pub width: Option<usize>,
    pub height: Option<usize>,
    pub items: Vec<Item>,
    /// `cursor ITEM`: the item the cursor starts on (D 11.2).
    pub cursor: Option<String>,
    /// `verbs`: a verbs menu of commands (D 11.2).
    pub verbs: bool,
}

/// The words of `when` up to the next `hide` or `disabled` as an
/// expression.
fn condition(row: &RawItem, word: &str) -> Option<Expr> {
    let words: Vec<&str> = row.tokens.iter().map(|t| t.text.as_str()).collect();
    let start = words
        .windows(2)
        .position(|w| w[0] == word && w[1] == "when")?
        + 2;
    let end = (start..words.len())
        .find(|&i| {
            (words[i] == "hide" || words[i] == "disabled") && words.get(i + 1) == Some(&"when")
        })
        .unwrap_or(words.len());
    crate::rs::parse::parse_expr(row.span(start, end)).ok()
}

/// The action written after an item's key, or its default (D 11.2); a
/// panel's `button` reads its action the same way (D 11.5).
pub fn action(m: &Model, ns: Option<&str>, key: &str, rest: &RawItem) -> Option<ItemAction> {
    let ns = rest.namespace.as_deref().or(ns);
    let written = !rest.tokens.is_empty() && !["hide", "disabled"].contains(&rest.key());
    if !written {
        if let Ok(d) = m.resolve_kind(ns, key, &[Kind::Command]) {
            return Some(ItemAction::Command(d.full.clone()));
        }
        return Some(ItemAction::Engine(key.to_lowercase()));
    }
    let w = rest.key();
    if w == "open" {
        let target = rest.word(1)?;
        let menu = m
            .resolve(ns, target.split('(').next().unwrap_or(target))
            .ok()?
            .full
            .clone();
        return Some(ItemAction::Open {
            menu,
            stack: rest.word(2) == Some("stack"),
        });
    }
    if w == "hold" {
        let panel = rest.word(1)?;
        return Some(ItemAction::Hold(
            m.resolve(ns, panel)
                .map_or(panel.to_string(), |d| d.full.clone()),
        ));
    }
    if w == "tab" {
        let tab = rest.word(1)?;
        return Some(ItemAction::Tab(
            m.resolve(ns, tab.split('(').next().unwrap_or(tab))
                .map_or(tab.to_string(), |d| d.full.clone()),
        ));
    }
    if w == "read" {
        let log = rest.word(1)?;
        return Some(ItemAction::Read(
            m.resolve(ns, log)
                .map_or(log.to_string(), |d| d.full.clone()),
        ));
    }
    // `new_game` carries its item's key: a `title` menu's choice is the
    // new game's `game.choice` (D 3.3, D 11.2)
    if w == "new_game" {
        return Some(ItemAction::Engine(format!("new_game:{key}")));
    }
    if names::is_vocabulary(w) {
        return Some(ItemAction::Engine(w.to_string()));
    }
    m.resolve_kind(ns, w, &[Kind::Command])
        .ok()
        .map(|d| ItemAction::Command(d.full.clone()))
}

/// `LxK` with `*` for "fit".
fn size(word: &str) -> (Option<usize>, Option<usize>) {
    let (w, h) = word.split_once('x').unwrap_or((word, "*"));
    (w.parse().ok(), h.parse().ok())
}

impl Menu {
    /// The menu `full`, or `None` when it is not a menu or is a list menu.
    pub fn read(m: &Model, full: &str) -> Option<Menu> {
        let def = m.defs.get(full).filter(|d| d.kind == Kind::Menu)?;
        let b = def.block()?;
        if b.has_arg("list") {
            return None;
        }
        let ns = b.namespace.clone();
        let context = b
            .arg_after("context")
            .map(|c| {
                names::candidates(ns.as_deref(), c)
                    .into_iter()
                    .find(|n| m.contexts.contains_key(n))
                    .unwrap_or_else(|| c.to_string())
            })
            .unwrap_or_else(|| "MENU".into());
        let (width, height) = b.arg_after("size").map(size).unwrap_or((None, None));
        let mut items = Vec::new();
        for item in &b.items {
            let (_, row) = item.marker();
            let key = row.key().to_string();
            let Some(action) = action(m, ns.as_deref(), &key, &row.shift(1)) else {
                continue;
            };
            items.push(Item {
                key,
                action,
                hide: condition(&row, "hide"),
                disabled: condition(&row, "disabled"),
                label: None,
            });
        }
        Some(Menu {
            full: full.to_string(),
            ns,
            context,
            is_final: b.has_arg("final"),
            width,
            height,
            items,
            cursor: b.arg_after("cursor").map(str::to_string),
            verbs: b.has_arg("verbs"),
        })
    }
}

/// One shown row: the item's index and whether it can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub item: usize,
    pub enabled: bool,
}

/// An open menu: its rows as evaluated when it opened and the cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub menu: Menu,
    pub rows: Vec<Row>,
    pub cursor: usize,
    /// The screen cell the window opens next to; `None`: the middle.
    pub at: Option<(usize, usize)>,
}

/// A condition's value; one that cannot be evaluated is false, so a
/// broken `hide when` shows the item and a broken `disabled when` lets it
/// be chosen.
fn holds(w: &mut World, menu: &Menu, e: &Expr) -> bool {
    let mut env = Env::new(BodyKind::Query, &menu.full, menu.ns.clone(), "<menu>");
    env.actor = w.s.player;
    matches!(w.eval(e, &mut env), Ok(Value::Bool(true)))
}

impl Layer {
    /// Opens `menu`: every item's conditions are evaluated now (D 11.2).
    pub fn open(w: &mut World, menu: Menu) -> Layer {
        let mut rows = Vec::new();
        for (i, item) in menu.items.iter().enumerate() {
            if item.hide.as_ref().is_some_and(|e| holds(w, &menu, e)) {
                continue;
            }
            // `leave_seat` shows while there are more seats than the
            // game's least; the last seat leaves by `quit` (M 8.2)
            if item.action == ItemAction::Engine("leave_seat".into())
                && w.s.seats.len() <= w.s.seat_range.0.max(1) as usize
            {
                continue;
            }
            // `save` shows dim where the player cannot save (M 5.2)
            let no_save = item.action == ItemAction::Engine("save".into()) && w.save_blocked();
            let enabled = !no_save && !item.disabled.as_ref().is_some_and(|e| holds(w, &menu, e));
            rows.push(Row { item: i, enabled });
        }
        // the `cursor` item when it can be chosen, else the first that can
        let cursor = menu
            .cursor
            .as_ref()
            .and_then(|k| {
                rows.iter()
                    .position(|r| r.enabled && &menu.items[r.item].key == k)
            })
            .or_else(|| rows.iter().position(|r| r.enabled))
            .unwrap_or(0);
        Layer {
            menu,
            rows,
            cursor,
            at: None,
        }
    }

    /// Moves the cursor to the next enabled row up or down, wrapping.
    /// The cursor to the first or the last row that can be chosen.
    pub fn move_to_end(&mut self, last: bool) {
        let rows: Vec<usize> = (0..self.rows.len())
            .filter(|&i| self.rows[i].enabled)
            .collect();
        if let Some(&i) = if last { rows.last() } else { rows.first() } {
            self.cursor = i;
        }
    }

    pub fn move_by(&mut self, step: isize) {
        let n = self.rows.len() as isize;
        if n == 0 {
            return;
        }
        let mut i = self.cursor as isize;
        for _ in 0..n {
            i = (i + step).rem_euclid(n);
            if self.rows[i as usize].enabled {
                self.cursor = i as usize;
                return;
            }
        }
    }

    /// The item under the cursor when it can be chosen.
    pub fn chosen(&self) -> Option<&Item> {
        let row = self.rows.get(self.cursor).filter(|r| r.enabled)?;
        Some(&self.menu.items[row.item])
    }
}

/// The open menus, bottom first (M 7.5).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Menus {
    pub layers: Vec<Layer>,
}

impl Menus {
    pub fn is_open(&self) -> bool {
        !self.layers.is_empty()
    }

    pub fn top(&mut self) -> Option<&mut Layer> {
        self.layers.last_mut()
    }

    pub fn position(&self, full: &str) -> Option<usize> {
        self.layers.iter().rposition(|l| l.menu.full == full)
    }

    /// `open NAME [stack]`: returns to the layer already open unless
    /// `stack`, else adds one. False when `full` is not a menu.
    pub fn open(&mut self, w: &mut World, full: &str, stack: bool) -> bool {
        let Some(menu) = Menu::read(w.m, full) else {
            return false;
        };
        if !stack && let Some(i) = self.position(full) {
            self.layers.truncate(i);
        }
        let layer = Layer::open(w, menu);
        self.layers.push(layer);
        true
    }

    /// `back`: closes the top layer unless it is `final`.
    pub fn back(&mut self) {
        if self.layers.last().is_some_and(|l| !l.menu.is_final) {
            self.layers.pop();
        }
    }

    /// `close`: closes the layers down to the topmost `final` one.
    pub fn close(&mut self) {
        let keep = self
            .layers
            .iter()
            .rposition(|l| l.menu.is_final)
            .map_or(0, |i| i + 1);
        self.layers.truncate(keep);
    }

    /// Leaving the menus for the game or out of it: every layer goes,
    /// `final` ones too.
    pub fn clear(&mut self) {
        self.layers.clear();
    }

    /// The key contexts of the open layers, bottom first.
    pub fn contexts(&self) -> impl Iterator<Item = &str> {
        self.layers.iter().map(|l| l.menu.context.as_str())
    }
}
