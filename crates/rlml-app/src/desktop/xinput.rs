//! Wired Xbox 360 pads on macOS (D 11.3, M 8.2). macOS has no driver for
//! them, so they are no HID devices and gilrs does not see them; this
//! reads them over USB with libusb instead, as raw events like gilrs'.
//! A pad is known by its XInput interface (vendor class, subclass 0x5d,
//! protocol 1), so pads by other makers work too.

use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusb::{Device, Direction, GlobalContext, TransferType, UsbContext};

use crate::pad::{Raw, Xinput};

/// These pads' ids come after gilrs' own.
const FIRST_ID: usize = 1000;

/// A pad's place on the bus, and its slot: id `FIRST_ID + slot`, the
/// lowest free one, so a pad plugged back in is the same player.
type Slots = Arc<Mutex<BTreeMap<(u8, u8), usize>>>;

/// The thread that looks for pads once a second, and one reading each.
pub fn spawn(tx: Sender<(usize, Raw)>) {
    std::thread::spawn(move || {
        let slots: Slots = Arc::default();
        loop {
            if let Ok(list) = GlobalContext::default().devices() {
                for device in list.iter() {
                    let place = (device.bus_number(), device.address());
                    if slots.lock().unwrap().contains_key(&place) {
                        continue;
                    }
                    let Some(ends) = xinput_ends(&device) else {
                        continue;
                    };
                    let Ok(handle) = device.open() else {
                        continue;
                    };
                    if handle.claim_interface(ends.interface).is_err() {
                        continue;
                    }
                    let slot = {
                        let mut slots = slots.lock().unwrap();
                        let slot = (0..).find(|s| !slots.values().any(|v| v == s)).unwrap();
                        slots.insert(place, slot);
                        slot
                    };
                    let (tx, slots) = (tx.clone(), slots.clone());
                    std::thread::spawn(move || {
                        read(&handle, &ends, FIRST_ID + slot, slot, &tx);
                        let _ = handle.release_interface(ends.interface);
                        slots.lock().unwrap().remove(&place);
                    });
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// An XInput interface and its endpoints.
struct Ends {
    interface: u8,
    input: u8,
    output: Option<u8>,
}

fn xinput_ends(device: &Device<GlobalContext>) -> Option<Ends> {
    let config = device.active_config_descriptor().ok()?;
    let iface = config
        .interfaces()
        .flat_map(|i| i.descriptors())
        .find(|d| d.class_code() == 0xff && d.sub_class_code() == 0x5d && d.protocol_code() == 1)?;
    let interrupt = |dir| {
        iface
            .endpoint_descriptors()
            .find(|e| e.direction() == dir && e.transfer_type() == TransferType::Interrupt)
            .map(|e| e.address())
    };
    Some(Ends {
        interface: iface.interface_number(),
        input: interrupt(Direction::In)?,
        output: interrupt(Direction::Out),
    })
}

/// Reads one pad until it is unplugged or the game ends.
fn read(
    handle: &rusb::DeviceHandle<GlobalContext>,
    ends: &Ends,
    id: usize,
    slot: usize,
    tx: &Sender<(usize, Raw)>,
) {
    let wait = Duration::from_millis(100);
    if let Some(out) = ends.output {
        // the ring lights the player's quarter: patterns 6–9 are 1–4
        let led = 6 + (slot % 4) as u8;
        let _ = handle.write_interrupt(out, &[0x01, 0x03, led], wait);
    }
    if tx.send((id, Raw::Connected)).is_err() {
        return;
    }
    let mut pad = Xinput::default();
    let mut buf = [0u8; 32];
    loop {
        match handle.read_interrupt(ends.input, &mut buf, wait) {
            Ok(n) => {
                let Some(now) = pad.read(&buf[..n]) else {
                    continue;
                };
                for raw in pad.changes(&now) {
                    if tx.send((id, raw)).is_err() {
                        return;
                    }
                }
                pad = now;
            }
            Err(rusb::Error::Timeout | rusb::Error::Interrupted) => {}
            Err(_) => {
                let _ = tx.send((id, Raw::Disconnected));
                return;
            }
        }
    }
}
