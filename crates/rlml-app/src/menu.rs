//! The menu window (M 7.5); the menus themselves are the core's
//! (`rlml_core::rt::menu`).

pub use rlml_core::rt::menu::*;

use rlml_core::rt::value::Value;
use rlml_core::rt::world::World;
use termplate_core::frame::{Frame, Role, str_width, wrap};
use termplate_core::layout::Rect;
use termplate_core::style::Border;

/// A text key's text, or `None` when the language has no such key.
fn text_of(w: &World, lang: &str, key: &str) -> Option<String> {
    let t = w.text(lang, key, &[]);
    (t != key).then_some(t)
}

/// A key without a text as words: `NEW_GAME` → `New game`.
fn plain(key: &str) -> String {
    let s = key
        .rsplit('.')
        .next()
        .unwrap_or(key)
        .replace('_', " ")
        .to_lowercase();
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Where a drawn menu is: its window and each shown row's line with the
/// row's index, for the mouse (M 8.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawn {
    pub window: Option<Rect>,
    pub rows: Vec<(Rect, usize)>,
}

impl Drawn {
    /// The row under screen cell (x, y).
    pub fn row_at(&self, x: usize, y: usize) -> Option<usize> {
        self.rows
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, i)| *i)
    }

    pub fn inside(&self, x: usize, y: usize) -> bool {
        self.window.is_some_and(|r| r.contains(x, y))
    }
}

/// The scene's dialogue window (M 7.4): `say`'s line, its speaker's name
/// in the border, at the bottom of the frame over the map; `wait confirm`
/// shows only a small mark.
pub fn draw_say(
    frame: &mut Frame,
    w: &World,
    lang: &str,
    pause: &rlml_core::rt::world::Pause,
    field: Option<&str>,
) {
    use rlml_core::rt::world::Pause;
    if let Pause::Ask { kind, .. } = pause {
        // a field: what has been typed, and a cursor (RS 9.7)
        let typed = field.unwrap_or("");
        let hint = match kind {
            rlml_core::rt::world::AskKind::Number { lo, hi } => format!(" {lo}..{hi} "),
            rlml_core::rt::world::AskKind::Text { max } => {
                format!(" {}/{max} ", typed.chars().count())
            }
        };
        let width = (frame.width.saturating_sub(4))
            .clamp(10, 40)
            .min(frame.width);
        let r = Rect::new(
            (frame.width - width) / 2,
            frame.height.saturating_sub(3),
            width,
            3.min(frame.height),
        );
        frame.set_area(vec!["SCENE".into()]);
        frame.fill(r, ' ', Role::Normal);
        frame.border(r, Border::Single, Role::Border);
        frame.text(r.x + 2, r.y, width.saturating_sub(4), &hint, Role::Title);
        frame.text(
            r.x + 2,
            r.y + 1,
            width.saturating_sub(4),
            &format!("{typed}_"),
            Role::Normal,
        );
        return;
    }
    let Pause::Say { key, args, speaker } = pause else {
        if matches!(pause, Pause::Confirm) {
            let (x, y) = (
                frame.width.saturating_sub(3),
                frame.height.saturating_sub(1),
            );
            frame.text(x, y, 3, " ▼ ", Role::Title);
        }
        return;
    };
    let text = w.text(lang, key, args);
    let width = (frame.width.saturating_sub(4))
        .clamp(10, 60)
        .min(frame.width);
    let inner = width.saturating_sub(4).max(1);
    let lines = wrap(&text, inner);
    let height = (lines.len() + 2).min(frame.height);
    let r = Rect::new(
        (frame.width - width) / 2,
        frame.height - height,
        width,
        height,
    );
    frame.set_area(vec!["SCENE".into()]);
    frame.fill(r, ' ', Role::Normal);
    frame.border(r, Border::Single, Role::Border);
    if let Some(s) = speaker {
        let name = format!(" {} ", w.name_text(lang, &Value::Entity(*s)));
        frame.text(r.x + 2, r.y, inner, &name, Role::Title);
    }
    for (i, line) in lines.iter().enumerate().take(height.saturating_sub(2)) {
        frame.text(r.x + 2, r.y + 1 + i, inner, line, Role::Normal);
    }
    frame.text(r.x + width - 3, r.y + height - 1, 1, "▼", Role::Title);
}

/// Draws the top layer as a window in the middle of the frame, or next to
/// its cell: the title in its border, the body text and the items, the
/// cursor's row selected and disabled ones dim.
pub fn draw(frame: &mut Frame, w: &World, lang: &str, layer: &Layer) -> Drawn {
    let full = &layer.menu.full;
    let title = text_of(w, lang, &format!("{full}.TITLE"));
    let body = text_of(w, lang, &format!("{full}.TEXT"));
    let items: Vec<String> = layer
        .rows
        .iter()
        .map(|r| {
            let item = &layer.menu.items[r.item];
            item.label.clone().unwrap_or_else(|| {
                text_of(w, lang, &format!("{full}.{}", item.key))
                    .unwrap_or_else(|| plain(&item.key))
            })
        })
        .collect();
    let fit = items
        .iter()
        .map(|s| str_width(s) + 2)
        .chain(title.iter().map(|t| str_width(t) + 2))
        .max()
        .unwrap_or(0)
        .max(12);
    let width = layer.menu.width.unwrap_or(fit + 2).min(frame.width).max(4);
    let inner = width - 2;
    let body_lines = body.as_deref().map(|b| wrap(b, inner)).unwrap_or_default();
    let gap = usize::from(!body_lines.is_empty());
    let height = layer
        .menu
        .height
        .unwrap_or(body_lines.len() + gap + items.len() + 2)
        .min(frame.height)
        .max(3);
    let (x, y) = match layer.at {
        // next to the cell, kept on the screen (M 8.1: the verb coin)
        Some((cx, cy)) => (
            (cx + 1).min(frame.width - width),
            cy.min(frame.height - height),
        ),
        None => ((frame.width - width) / 2, (frame.height - height) / 2),
    };
    let r = Rect::new(x, y, width, height);
    let mut drawn = Drawn {
        window: Some(r),
        rows: vec![],
    };
    frame.set_area(vec!["MENU".into(), full.clone()]);
    frame.fill(r, ' ', Role::Normal);
    frame.border(r, Border::Single, Role::Border);
    if let Some(t) = &title {
        let t = format!(" {t} ");
        let x = r.x + (width.saturating_sub(str_width(&t))) / 2;
        frame.text(x, r.y, inner, &t, Role::Title);
    }
    let mut y = r.y + 1;
    let bottom = r.y + height - 1;
    for line in &body_lines {
        if y < bottom {
            frame.text(r.x + 1, y, inner, line, Role::Normal);
            y += 1;
        }
    }
    y += gap;
    for (i, (row, text)) in layer.rows.iter().zip(&items).enumerate() {
        if y >= bottom {
            break;
        }
        let role = if !row.enabled {
            Role::Disabled
        } else if i == layer.cursor {
            Role::Selected
        } else {
            Role::Normal
        };
        let line = termplate_core::frame::fit(
            &format!(" {text}"),
            inner,
            termplate_core::model::Align::Left,
        );
        frame.text(r.x + 1, y, inner, &line, role);
        drawn.rows.push((Rect::new(r.x + 1, y, inner, 1), i));
        y += 1;
    }
    drawn
}
