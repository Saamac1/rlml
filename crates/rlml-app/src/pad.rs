//! Pads (D 11.3, M 8.2): raw button and stick events turned into presses
//! with the place-based names of `pad` sections. A button held when
//! another is pressed makes a chord (`lb+start`), and a stick gives its
//! direction once when it crosses the deadzone. The front end's reader
//! (gilrs in the terminal) only forwards raw events, so this stays
//! testable without a device.

use std::collections::{BTreeMap, BTreeSet};

use crate::input::PadPress;

/// A pad's raw event: a button by name pressed or released, or a stick or
/// d-pad axis by name (`lstick.x`, `lstick.y`, `rstick.x`, `rstick.y`,
/// `dpad.x`, `dpad.y`) moved to a value in -1.0..=1.0, up and right
/// positive.
#[derive(Debug, Clone, PartialEq)]
pub enum Raw {
    Button { name: String, down: bool },
    Axis { name: String, value: f32 },
    Connected,
    Disconnected,
}

/// What one pad holds now.
#[derive(Debug, Clone, Default)]
pub struct PadState {
    held: BTreeSet<String>,
    /// Each axis' side past the deadzone: -1, 0 or 1.
    sides: BTreeMap<String, i8>,
}

impl PadState {
    /// The button or stick side a raw event lets go, if any: call before
    /// `event`, which updates the state (RLML-tahti step 3).
    pub fn released(&self, raw: &Raw, deadzone: f32) -> Option<String> {
        match raw {
            Raw::Button { name, down: false } => self.held.contains(name).then(|| name.clone()),
            Raw::Axis { name, value } => {
                let was = self.sides.get(name).copied().unwrap_or(0);
                let side = side(was, *value, deadzone);
                if was == 0 || side == was {
                    return None;
                }
                let (stick, axis) = name.rsplit_once('.')?;
                let dir = match (axis, was) {
                    ("x", 1) => "right",
                    ("x", _) => "left",
                    ("y", 1) => "up",
                    _ => "down",
                };
                Some(format!("{stick}.{dir}"))
            }
            _ => None,
        }
    }

    /// The press a raw event makes, if any; `deadzone` is a share of the
    /// stick's reach.
    pub fn event(&mut self, raw: &Raw, deadzone: f32) -> Option<PadPress> {
        match raw {
            Raw::Button { name, down: true } => {
                let held: Vec<String> = self.held.iter().filter(|h| *h != name).cloned().collect();
                self.held.insert(name.clone());
                Some(PadPress {
                    button: name.clone(),
                    held,
                })
            }
            Raw::Button { name, down: false } => {
                self.held.remove(name);
                None
            }
            Raw::Axis { name, value } => {
                let was = self.sides.get(name).copied().unwrap_or(0);
                let side = side(was, *value, deadzone);
                self.sides.insert(name.clone(), side);
                if side == 0 || side == was {
                    return None;
                }
                let (stick, axis) = name.rsplit_once('.')?;
                let dir = match (axis, side) {
                    ("x", 1) => "right",
                    ("x", _) => "left",
                    ("y", 1) => "up",
                    _ => "down",
                };
                Some(PadPress {
                    button: format!("{stick}.{dir}"),
                    held: self.held.iter().cloned().collect(),
                })
            }
            Raw::Connected | Raw::Disconnected => None,
        }
    }
}

/// An axis' side past the deadzone: -1, 0 or 1. A stick that is out
/// stays out until it comes back inside half the deadzone, so one that
/// shakes at the edge gives its direction once (M 8.2).
fn side(was: i8, value: f32, deadzone: f32) -> i8 {
    if value > deadzone {
        1
    } else if value < -deadzone {
        -1
    } else if (was == 1 && value > deadzone / 2.0) || (was == -1 && value < -deadzone / 2.0) {
        was
    } else {
        0
    }
}

/// A gilrs event as a raw event: the reader's part that both the
/// terminal (a thread) and the browser (polled each frame) share.
#[cfg(feature = "gilrs")]
pub fn from_gilrs(ev: gilrs::EventType) -> Option<Raw> {
    use gilrs::{Axis, Button, EventType};
    let button = |b: Button| {
        Some(match b {
            Button::South => "south",
            Button::East => "east",
            Button::West => "west",
            Button::North => "north",
            Button::LeftTrigger => "lb",
            Button::RightTrigger => "rb",
            Button::LeftTrigger2 => "lt",
            Button::RightTrigger2 => "rt",
            Button::Start => "start",
            Button::Select => "select",
            Button::LeftThumb => "lstick",
            Button::RightThumb => "rstick",
            Button::DPadUp => "dpad.up",
            Button::DPadDown => "dpad.down",
            Button::DPadLeft => "dpad.left",
            Button::DPadRight => "dpad.right",
            _ => return None,
        })
    };
    Some(match ev {
        EventType::ButtonPressed(b, _) => Raw::Button {
            name: button(b)?.to_string(),
            down: true,
        },
        EventType::ButtonReleased(b, _) => Raw::Button {
            name: button(b)?.to_string(),
            down: false,
        },
        EventType::AxisChanged(a, value, _) => {
            let name = match a {
                Axis::LeftStickX => "lstick.x",
                Axis::LeftStickY => "lstick.y",
                Axis::RightStickX => "rstick.x",
                Axis::RightStickY => "rstick.y",
                Axis::DPadX => "dpad.x",
                Axis::DPadY => "dpad.y",
                _ => return None,
            };
            Raw::Axis {
                name: name.to_string(),
                value,
            }
        }
        EventType::Connected => Raw::Connected,
        EventType::Disconnected => Raw::Disconnected,
        _ => return None,
    })
}

/// What a wired Xbox 360 pad holds, read from its 20-byte input report
/// (the reader is `desktop::xinput`). The default is a pad let go.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Xinput {
    /// Report bytes 2 and 3: the d-pad, start, back, the sticks' clicks,
    /// the shoulders, the guide button and the four faces.
    buttons: u16,
    /// The analog triggers as buttons.
    lt: bool,
    rt: bool,
    /// The sticks: left x, left y, right x, right y, up positive.
    axes: [i16; 4],
}

/// The report's button bits by place-based name, bit 0 of byte 2 first.
/// The guide button (0x0400) has no name in `pad` sections.
const XINPUT_BUTTONS: [(u16, &str); 14] = [
    (0x0001, "dpad.up"),
    (0x0002, "dpad.down"),
    (0x0004, "dpad.left"),
    (0x0008, "dpad.right"),
    (0x0010, "start"),
    (0x0020, "select"),
    (0x0040, "lstick"),
    (0x0080, "rstick"),
    (0x0100, "lb"),
    (0x0200, "rb"),
    (0x1000, "south"),
    (0x2000, "east"),
    (0x4000, "west"),
    (0x8000, "north"),
];

const XINPUT_AXES: [&str; 4] = ["lstick.x", "lstick.y", "rstick.x", "rstick.y"];

impl Xinput {
    /// The pad after `report`, or `None` when it is not an input report
    /// (the pad also tells its LEDs and rumble).
    pub fn read(&self, report: &[u8]) -> Option<Xinput> {
        if report.len() < 14 || report[0] != 0x00 || report[1] < 14 {
            return None;
        }
        let word = |i: usize| i16::from_le_bytes([report[i], report[i + 1]]);
        // a trigger presses past a quarter and lets go under an eighth, so
        // a finger resting on it does not chatter
        let trigger = |was: bool, v: u8| if was { v >= 32 } else { v >= 64 };
        Some(Xinput {
            buttons: u16::from_le_bytes([report[2], report[3]]),
            lt: trigger(self.lt, report[4]),
            rt: trigger(self.rt, report[5]),
            axes: [word(6), word(8), word(10), word(12)],
        })
    }

    /// The raw events that take the pad from `self` to `now`.
    pub fn changes(&self, now: &Xinput) -> Vec<Raw> {
        let mut out = vec![];
        for (bit, name) in XINPUT_BUTTONS {
            let down = now.buttons & bit != 0;
            if (self.buttons & bit != 0) != down {
                out.push(Raw::Button {
                    name: name.into(),
                    down,
                });
            }
        }
        for (name, was, down) in [("lt", self.lt, now.lt), ("rt", self.rt, now.rt)] {
            if was != down {
                out.push(Raw::Button {
                    name: name.into(),
                    down,
                });
            }
        }
        for (i, name) in XINPUT_AXES.iter().enumerate() {
            if self.axes[i] != now.axes[i] {
                out.push(Raw::Axis {
                    name: (*name).into(),
                    value: (f32::from(now.axes[i]) / 32767.0).clamp(-1.0, 1.0),
                });
            }
        }
        out
    }
}
