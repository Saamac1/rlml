//! WAV files: 16-bit PCM out, and 16-bit PCM in for the tests.

use crate::RATE;
use std::io::{self, Write};

/// Writes 16-bit PCM samples (-1..1) with `channels` interleaved.
pub fn write(w: &mut impl Write, samples: &[f32], channels: u16) -> io::Result<()> {
    let data = (samples.len() * 2) as u32;
    let block = channels as u32 * 2;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&RATE.to_le_bytes())?;
    w.write_all(&(RATE * block).to_le_bytes())?;
    w.write_all(&(block as u16).to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data.to_le_bytes())?;
    let mut buf = Vec::with_capacity(samples.len() * 2);
    for &x in samples {
        buf.extend_from_slice(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    w.write_all(&buf)
}

/// Reads a 16-bit PCM WAV: its rate, channels and samples (-1..1).
pub fn read(bytes: &[u8]) -> Result<(u32, u16, Vec<f32>), String> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut i = 12;
    let (mut rate, mut channels, mut bits) = (0, 0, 0);
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let len = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &bytes[i + 8..(i + 8 + len).min(bytes.len())];
        match id {
            b"fmt " if body.len() >= 16 => {
                channels = u16::from_le_bytes([body[2], body[3]]);
                rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
                bits = u16::from_le_bytes([body[14], body[15]]);
            }
            b"data" => {
                if bits != 16 {
                    return Err(format!("{bits}-bit WAV; only 16-bit is read"));
                }
                let s = body
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                    .collect();
                return Ok((rate, channels, s));
            }
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
    Err("no data in the WAV file".into())
}
