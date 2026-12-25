//! The pads' reader (D 11.3, M 8.2): gilrs events as raw events, which
//! `crate::pad::PadState` turns into presses.

use crate::pad::Raw;

/// The pads' reading thread: gilrs events as raw events by pad id, sent
/// to the front end's loop. Without pad support (no permission, no backend)
/// the thread ends and the game plays from the keyboard. On macOS wired
/// Xbox 360 pads, which gilrs does not see, come from `xinput`'s threads.
pub fn spawn() -> std::sync::mpsc::Receiver<(usize, Raw)> {
    let (tx, rx) = std::sync::mpsc::channel();
    #[cfg(all(feature = "xinput", target_os = "macos"))]
    super::xinput::spawn(tx.clone());
    std::thread::spawn(move || {
        let Ok(mut gilrs) = gilrs::Gilrs::new() else {
            return;
        };
        for (id, _) in gilrs.gamepads() {
            if tx.send((usize::from(id), Raw::Connected)).is_err() {
                return;
            }
        }
        loop {
            let Some(ev) = gilrs.next_event_blocking(Some(std::time::Duration::from_millis(100)))
            else {
                continue;
            };
            let Some(raw) = crate::pad::from_gilrs(ev.event) else {
                continue;
            };
            if tx.send((usize::from(ev.id), raw)).is_err() {
                return;
            }
        }
    });
    rx
}
