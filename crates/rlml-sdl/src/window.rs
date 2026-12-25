//! The window's loop: frames drawn as they come, and keys, the mouse, pads
//! and new sizes read in between, as `rlml-tui` does in the terminal.

use std::path::Path;
use std::time::{Duration, Instant};

use rlml_app::app::{App, Reloader};
use rlml_app::desktop;
use rlml_app::events::{Event, Feed};
use rlml_app::sound::SoundOut;
use rlml_core::model::Model;
use termplate_sdl::{Canvas, Font, Grid, Input, Options, Window};

/// The window of [`play`].
#[derive(Debug, Clone)]
pub struct Setup {
    pub title: String,
    /// `dos8x16`, `dos8x8` or a PNG picture (`termplate_sdl::Font::open`).
    pub font: String,
    /// A font pixel's size in points.
    pub zoom: usize,
}

/// Plays a new game in a window until the player quits or closes it. A
/// runtime error ends the game and is returned. `log_out` gets the last
/// game's input log (M 4.4), also when a runtime error ends it, `data` is
/// the game's data folder (D 3.2) and `dev` turns development mode on.
pub fn play<'m>(
    m: &'m Model,
    seed: u64,
    setup: Setup,
    log_out: Option<&Path>,
    data: Option<&Path>,
    dev: Option<Reloader<'m>>,
    sound: Option<Box<dyn SoundOut>>,
) -> Result<(), String> {
    let font = Font::open(&setup.font)?.with_dos_characters();
    let options = Options {
        title: setup.title,
        zoom: setup.zoom,
        grid: Grid::Follow,
        ..Options::default()
    };
    let mut window = Window::open(options, font)?;
    let mut app = App::new(m, seed, window.cells())?;
    app.set_sound(sound);
    app.dev = dev.is_some();
    app.reloader = dev;
    if let Some(dir) = data {
        desktop::set_data(&mut app, dir)?;
    }
    let result = run(&mut app, &mut window, Duration::ZERO, &mut |_, _| {});
    if let Some(path) = log_out {
        desktop::write_log(&app, path);
    }
    result
}

/// Plays `app` in `window` until it quits. The game's clock starts from
/// `clock`, where keys pressed before the window left it. `paint` draws
/// the program's own pictures over each frame's cells.
pub fn run(
    app: &mut App<'_>,
    window: &mut Window,
    clock: Duration,
    paint: &mut dyn FnMut(&App<'_>, &mut Canvas),
) -> Result<(), String> {
    // the mouse is on unless the player's settings turn it off (D 3.2)
    let mouse = app.m.settings().get("mouse").and_then(|i| i.word(1)) != Some("off");
    app.view.truecolor = true;
    app.key_releases = true;
    // the layouts' `portrait` looks at the pixels (M 7.1)
    let (w, h) = window.cells();
    app.pixels = Some((window.canvas.width(), window.canvas.height()));
    app.resize(w, h);
    let start = Instant::now();
    let pads = desktop::pad::spawn();
    let mut feed = Feed::default();
    loop {
        // in-between frames first, each shown `frame` long (M 7.2)
        let mut cues = std::mem::take(&mut app.frame_cues).into_iter();
        for f in std::mem::take(&mut app.frames) {
            window.canvas.draw(&f);
            paint(app, &mut window.canvas);
            window.present()?;
            // a frame's sounds play as it shows (M 7.6)
            app.play_cues(cues.next().unwrap_or_default());
            std::thread::sleep(app.frame_time());
        }
        let frame = app.draw();
        window.canvas.draw(&frame);
        paint(app, &mut window.canvas);
        window.present()?;
        if app.quit {
            return Ok(());
        }
        // SDL waits whole milliseconds, and none would spin
        let inputs = window.read(app.wait().max(Duration::from_millis(1)))?;
        let closed = inputs.contains(&Input::Quit);
        app.pixels = Some((window.canvas.width(), window.canvas.height()));
        let paced = app.paced();
        let events: Vec<Event> = inputs
            .into_iter()
            .filter_map(|i| event(i, paced, mouse))
            .chain(pads.try_iter().map(|(id, raw)| Event::Pad(id, raw)))
            .collect();
        feed.apply(app, events, clock + start.elapsed())?;
        if closed && !app.quit {
            // an error in saving is told, but the window is gone already
            if let Err(e) = app.close() {
                eprintln!("{e}");
            }
            return Ok(());
        }
        app.tick(clock + start.elapsed())?;
    }
}

/// An input in the app's terms. At a pace a held key does not repeat,
/// since a held `latch` repeats by itself (RLML-tahti step 4).
fn event(input: Input, paced: bool, mouse: bool) -> Option<Event> {
    Some(match input {
        Input::Key { repeat: true, .. } if paced => return None,
        Input::Key { binding, .. } => Event::Key(binding),
        Input::KeyUp(binding) => Event::KeyRelease(binding),
        Input::Resize(w, h) => Event::Resize(w, h),
        Input::Quit => return None,
        _ if !mouse => return None,
        Input::Mouse { binding, x, y } => Event::Press { binding, x, y },
        Input::MouseUp => Event::Release,
        Input::MouseMove { x, y } => Event::Move { x, y },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use termplate_core::keys::parse_binding;

    #[test]
    fn inputs_in_the_apps_terms() {
        let k = parse_binding("k").unwrap();
        let key = |repeat| Input::Key {
            binding: k.clone(),
            repeat,
        };
        assert_eq!(event(key(false), true, true), Some(Event::Key(k.clone())));
        assert_eq!(event(key(true), false, true), Some(Event::Key(k.clone())));
        assert_eq!(event(key(true), true, true), None, "a held key at a pace");
        assert_eq!(
            event(Input::KeyUp(k.clone()), true, true),
            Some(Event::KeyRelease(k.clone()))
        );
        let at = Input::MouseMove { x: 1, y: 2 };
        assert_eq!(
            event(at.clone(), false, true),
            Some(Event::Move { x: 1, y: 2 })
        );
        assert_eq!(event(at, false, false), None, "mouse off");
        assert_eq!(
            event(Input::Resize(3, 4), false, false),
            Some(Event::Resize(3, 4))
        );
    }
}
