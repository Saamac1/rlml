//! Sound files (D 12.1 `audio`): WAV, OGG Vorbis and MP3, told apart by
//! their content, decoded with symphonia.
//!
//! The samples go into [`Pcm`], a list of fixed chunks that fills from the
//! front. Reading never locks or allocates: a chunk is there or it is not
//! yet. A whole sound is decoded before the game starts; a `stream` is
//! decoded by a thread of its own while it plays, and a read past what is
//! decoded is silence and counts an underrun.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Values (not frames) in one chunk.
const CHUNK: usize = 1 << 16;
/// Most chunks: about 46 minutes of stereo at 48 kHz.
const MAX_CHUNKS: usize = 4096;
/// A stream shorter than this warns (D 12.1).
pub const SHORT_STREAM: f32 = 5.0;

/// Decoded samples, at most two channels, interleaved.
pub struct Pcm {
    pub rate: u32,
    pub channels: usize,
    chunks: Box<[OnceLock<Box<[f32]>>]>,
    /// Frames decoded so far.
    filled: AtomicUsize,
    done: AtomicBool,
    underruns: AtomicU64,
    /// Why decoding stopped early, for a stream.
    pub error: OnceLock<String>,
}

impl std::fmt::Debug for Pcm {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "Pcm({} Hz, {} ch, {} frames{})",
            self.rate,
            self.channels,
            self.frames(),
            if self.done() { "" } else { ", decoding" }
        )
    }
}

impl Pcm {
    pub(crate) fn empty(rate: u32, channels: usize) -> Pcm {
        Pcm {
            rate,
            channels,
            chunks: (0..MAX_CHUNKS).map(|_| OnceLock::new()).collect(),
            filled: AtomicUsize::new(0),
            done: AtomicBool::new(false),
            underruns: AtomicU64::new(0),
            error: OnceLock::new(),
        }
    }

    /// Samples given in memory (tests, generated sounds).
    pub fn from_samples(rate: u32, channels: usize, samples: &[f32]) -> Pcm {
        let p = Pcm::empty(rate, channels);
        let mut w = Writer::new(&p);
        w.push(samples).expect("too long");
        w.finish();
        p
    }

    /// Frames decoded so far.
    #[inline]
    pub fn frames(&self) -> usize {
        self.filled.load(Ordering::Acquire)
    }

    /// Is all of it decoded?
    #[inline]
    pub fn done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.rate as f32
    }

    /// Reads past what was decoded so far.
    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    pub(crate) fn underrun(&self) {
        self.underruns.fetch_add(1, Ordering::Relaxed);
    }

    /// One value; 0 outside what is decoded.
    #[inline]
    pub fn get(&self, frame: usize, channel: usize) -> f32 {
        let k = frame * self.channels + channel.min(self.channels - 1);
        match self.chunks.get(k / CHUNK).and_then(|c| c.get()) {
            Some(c) => c.get(k % CHUNK).copied().unwrap_or(0.0),
            None => 0.0,
        }
    }
}

/// Fills a [`Pcm`] from the front.
pub(crate) struct Writer<P: std::ops::Deref<Target = Pcm>> {
    pcm: P,
    buf: Vec<f32>,
    chunk: usize,
    values: usize,
}

impl<P: std::ops::Deref<Target = Pcm>> Writer<P> {
    pub(crate) fn new(pcm: P) -> Writer<P> {
        Writer {
            pcm,
            buf: Vec::with_capacity(CHUNK),
            chunk: 0,
            values: 0,
        }
    }

    pub(crate) fn push(&mut self, mut s: &[f32]) -> Result<(), String> {
        while !s.is_empty() {
            let n = (CHUNK - self.buf.len()).min(s.len());
            self.buf.extend_from_slice(&s[..n]);
            s = &s[n..];
            if self.buf.len() == CHUNK {
                self.flush()?;
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), String> {
        if self.buf.is_empty() {
            return Ok(());
        }
        if self.chunk >= MAX_CHUNKS {
            return Err("the sound is too long (about 46 minutes at most)".into());
        }
        self.values += self.buf.len();
        let full = std::mem::replace(&mut self.buf, Vec::with_capacity(CHUNK));
        let _ = self.pcm.chunks[self.chunk].set(full.into_boxed_slice());
        self.chunk += 1;
        self.pcm
            .filled
            .store(self.values / self.pcm.channels, Ordering::Release);
        Ok(())
    }

    pub(crate) fn finish(mut self) {
        let _ = self.flush();
        self.pcm.done.store(true, Ordering::Release);
    }
}

/// An opened file: its format reader and decoder, ready to decode.
struct Source {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track: u32,
    rate: u32,
    channels: usize,
    /// Frames, if the file says.
    frames: Option<u64>,
}

fn open(path: &Path) -> Result<Source, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    open_source(Box::new(file))
}

fn open_source(media: Box<dyn symphonia::core::io::MediaSource>) -> Result<Source, String> {
    let mss = MediaSourceStream::new(media, Default::default());
    // the format is told from the content, not the file's extension
    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| match e {
            Error::Unsupported(_) => "not a WAV, OGG Vorbis or MP3 file".to_string(),
            e => e.to_string(),
        })?;
    let format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no sound in the file")?;
    let params = &track.codec_params;
    let decoder = symphonia::default::get_codecs()
        .make(params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let rate = params.sample_rate.ok_or("the file gives no sample rate")?;
    let channels = params.channels.map(|c| c.count()).unwrap_or(1).clamp(1, 2);
    Ok(Source {
        track: track.id,
        frames: params.n_frames,
        format,
        decoder,
        rate,
        channels,
    })
}

/// A file being decoded into a [`Pcm`], a packet at a time. More than two
/// channels keep the first two.
pub(crate) struct Decoding<P: std::ops::Deref<Target = Pcm>> {
    src: Source,
    w: Writer<P>,
    buf: Option<SampleBuffer<f32>>,
    two: Vec<f32>,
}

impl<P: std::ops::Deref<Target = Pcm>> Decoding<P> {
    fn new(src: Source, pcm: P) -> Decoding<P> {
        Decoding {
            src,
            w: Writer::new(pcm),
            buf: None,
            two: vec![],
        }
    }

    /// Decodes the next packet; `false` at the end of the file.
    pub(crate) fn step(&mut self) -> Result<bool, String> {
        let src = &mut self.src;
        let packet = match src.format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(false);
            }
            Err(Error::ResetRequired) => return Ok(false),
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != src.track {
            return Ok(true);
        }
        let decoded = match src.decoder.decode(&packet) {
            Ok(d) => d,
            // a damaged packet is skipped, as players do
            Err(Error::DecodeError(_)) => return Ok(true),
            Err(e) => return Err(e.to_string()),
        };
        let spec = *decoded.spec();
        let b = match &mut self.buf {
            Some(b) if b.capacity() >= decoded.capacity() * spec.channels.count() => b,
            _ => self
                .buf
                .insert(SampleBuffer::new(decoded.capacity() as u64, spec)),
        };
        b.copy_interleaved_ref(decoded);
        let n = spec.channels.count();
        if n <= 2 {
            self.w.push(b.samples())?;
        } else {
            self.two.clear();
            for f in b.samples().chunks(n) {
                self.two.extend_from_slice(&f[..2]);
            }
            self.w.push(&self.two)?;
        }
        Ok(true)
    }

    /// What was decoded is all there will be.
    pub(crate) fn finish(self) {
        self.w.finish();
    }
}

/// Decodes all of `src` into `pcm`.
fn decode(src: Source, pcm: &Pcm) -> Result<(), String> {
    let mut d = Decoding::new(src, pcm);
    let end = loop {
        match d.step() {
            Ok(true) => {}
            Ok(false) => break Ok(()),
            Err(e) => break Err(e),
        }
    };
    d.finish();
    end?;
    if pcm.frames() == 0 {
        return Err("the file holds no samples".into());
    }
    Ok(())
}

/// Opens a file's bytes to be decoded later: the samples it will fill, the
/// decoding, and its frames if the file says.
pub(crate) fn open_bytes(
    data: Vec<u8>,
) -> Result<(Decoding<Arc<Pcm>>, Arc<Pcm>, Option<u64>), String> {
    let src = open_source(Box::new(std::io::Cursor::new(data)))?;
    let pcm = Arc::new(Pcm::empty(src.rate, src.channels));
    let frames = src.frames;
    Ok((Decoding::new(src, pcm.clone()), pcm, frames))
}

/// Decodes a whole file.
pub fn load(path: &Path) -> Result<Pcm, String> {
    let src = open(path)?;
    let pcm = Pcm::empty(src.rate, src.channels);
    decode(src, &pcm)?;
    Ok(pcm)
}

/// Decodes a whole file from its bytes (the browser's game holds its
/// files in memory).
pub fn load_bytes(data: Vec<u8>) -> Result<Pcm, String> {
    let src = open_source(Box::new(std::io::Cursor::new(data)))?;
    let pcm = Pcm::empty(src.rate, src.channels);
    decode(src, &pcm)?;
    Ok(pcm)
}

/// Opens a file as a stream: a thread decodes it while it plays. The
/// length is known only if the file gives it.
pub fn stream(path: &Path) -> Result<(Arc<Pcm>, Option<f32>), String> {
    let src = open(path)?;
    let seconds = src.frames.map(|f| f as f32 / src.rate as f32);
    let pcm = Arc::new(Pcm::empty(src.rate, src.channels));
    let p = pcm.clone();
    let name: PathBuf = path.into();
    std::thread::Builder::new()
        .name(format!("rlml-stream {}", name.display()))
        .spawn(move || {
            if let Err(e) = decode(src, &p) {
                let _ = p.error.set(e);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok((pcm, seconds))
}

/// Four-point Hermite between `x0` and `x1` at `t` (0..1).
#[inline]
pub fn hermite(xm1: f32, x0: f32, x1: f32, x2: f32, t: f32) -> f32 {
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b = w + a;
    (((a * t) - b) * t + c) * t + x0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_fill_from_the_front() {
        let s: Vec<f32> = (0..CHUNK * 3 + 10).map(|i| i as f32).collect();
        let p = Pcm::from_samples(44_100, 2, &s);
        assert!(p.done());
        assert_eq!(p.frames(), s.len() / 2);
        assert_eq!(p.get(CHUNK, 1), (2 * CHUNK + 1) as f32);
        assert_eq!(p.get(p.frames() - 1, 1), s[s.len() - 1]);
        assert_eq!(p.get(p.frames() + 5, 0), 0.0);
    }

    #[test]
    fn hermite_passes_its_points() {
        assert_eq!(hermite(0.0, 1.0, 2.0, 3.0, 0.0), 1.0);
        assert!((hermite(0.0, 1.0, 2.0, 3.0, 0.5) - 1.5).abs() < 1e-6);
        assert!((hermite(0.0, 1.0, 2.0, 3.0, 1.0) - 2.0).abs() < 1e-6);
    }
}
