//! A game drawn without a window: every character of the minigame's screen
//! has a picture, and the picture is as large as the screen.

use std::path::{Path, PathBuf};

use rlml_app::app::App;
use rlml_core::load::{Files, Root};
use rlml_sdl::termplate_sdl::Font;
use termplate_core::frame::WIDE_CONT;

struct Disk(PathBuf);

impl Disk {
    fn path(&self, root: Root, path: &str) -> Option<PathBuf> {
        match root {
            Root::Game => Some(self.0.join("esimerkit/mini").join(path)),
            Root::Engine => Some(self.0.join(path)),
            Root::User => None,
        }
    }
}

impl Files for Disk {
    fn read(&self, root: Root, path: &str) -> Option<String> {
        std::fs::read_to_string(self.path(root, path)?).ok()
    }

    fn list(&self, root: Root, dir: &str) -> Option<Vec<String>> {
        let entries = std::fs::read_dir(self.path(root, dir)?).ok()?;
        Some(
            entries
                .flatten()
                .map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    if e.path().is_dir() { name + "/" } else { name }
                })
                .collect(),
        )
    }
}

#[test]
fn the_minigame_in_both_dos_fonts() {
    let files = Disk(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let (m, report) = rlml_core::check_game(&files, "game.rlml");
    assert!(!report.has_errors());
    let mut app = App::new(&m, 7, (80, 25)).unwrap();
    app.view.truecolor = true;
    for (font, height) in [(Font::dos_8x8(), 200), (Font::dos_8x16(), 400)] {
        for cell in &app.draw().cells {
            assert!(
                cell.ch == WIDE_CONT || font.find(cell.ch).is_some(),
                "{:?} has no picture",
                cell.ch
            );
        }
        let c = rlml_sdl::picture(&mut app, font);
        assert_eq!((c.width(), c.height()), (640, height));
        assert!(c.pixels().iter().any(|p| *p != 0), "something shows");
        // `RLML_SHOTS=DIR cargo test -p rlml-sdl` keeps the pictures
        if let Some(dir) = std::env::var_os("RLML_SHOTS") {
            let path = Path::new(&dir).join(format!("mini-{height}.png"));
            c.save_png(&path).unwrap();
        }
    }
}
