//! Sound value forms (D 2.4, D 12.4): frequency, note, semitone, cent,
//! ratio, percent, time and plain number, each optionally a range
//! (`95..110hz`) that is drawn anew on every play.

use std::fmt;

/// What a value measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `440hz`, `2.5khz`; held in Hz.
    Freq,
    /// `A4`, `C#5`, `Eb3`; held in Hz (A4 = 440 Hz).
    Note,
    /// `+7st`, `-12st`; held in semitones.
    Semis,
    /// `20c`; held in cents.
    Cents,
    /// `1.4`, `0.5`: a decimal without a unit.
    Ratio,
    /// `45%`; held as a fraction (0.45).
    Percent,
    /// `500ms`, `2s`; held in seconds.
    Time,
    /// `7`, `-3`: an integer without a unit.
    Int,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::Freq => "a frequency (`440hz`)",
            Kind::Note => "a note (`A4`)",
            Kind::Semis => "a semitone step (`+7st`)",
            Kind::Cents => "cents (`20c`)",
            Kind::Ratio => "a ratio (`1.4`)",
            Kind::Percent => "a percent (`45%`)",
            Kind::Time => "a time (`40ms`)",
            Kind::Int => "a number",
        })
    }
}

/// A value or a range of values of one kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Var {
    pub kind: Kind,
    pub lo: f32,
    pub hi: f32,
}

impl Var {
    pub fn fixed(kind: Kind, v: f32) -> Var {
        Var { kind, lo: v, hi: v }
    }

    /// The value at `u` in 0..1 (a fixed value ignores `u`).
    pub fn at(&self, u: f32) -> f32 {
        if self.lo == self.hi {
            self.lo
        } else {
            self.lo + (self.hi - self.lo) * u
        }
    }

    pub fn is_range(&self) -> bool {
        self.lo != self.hi
    }
}

/// Reads one token as a sound value, or says why it is not one.
pub fn parse(tok: &str) -> Result<Var, String> {
    if let Some((a, b)) = tok.split_once("..") {
        let hi = one(b)?;
        let lo = match one(a) {
            // the unit may be written once, after the range (`95..110hz`)
            Ok((Kind::Int | Kind::Ratio, _)) | Err(_)
                if !matches!(hi.0, Kind::Int | Kind::Ratio) =>
            {
                one(&format!("{a}{}", unit_of(b))).map_err(|_| bad(tok))?
            }
            Ok(v) => v,
            Err(e) => return Err(e),
        };
        let (lo_kind, hi_kind) = (lo.0, hi.0);
        if lo_kind != hi_kind && !(is_pitch(lo_kind) && is_pitch(hi_kind)) {
            return Err(format!(
                "`{tok}`: the ends of a range are {lo_kind} and {hi_kind}"
            ));
        }
        let kind = if is_pitch(lo_kind) {
            Kind::Freq
        } else {
            lo_kind
        };
        return Ok(Var {
            kind: if lo_kind == hi_kind { lo_kind } else { kind },
            lo: lo.1,
            hi: hi.1,
        });
    }
    let (kind, v) = one(tok)?;
    Ok(Var::fixed(kind, v))
}

fn is_pitch(k: Kind) -> bool {
    matches!(k, Kind::Freq | Kind::Note)
}

fn bad(tok: &str) -> String {
    format!("`{tok}` is not a sound value")
}

fn unit_of(tok: &str) -> &str {
    let i = tok
        .rfind(|c: char| c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    &tok[i..]
}

/// Is `tok` a note name (`A4`, `C#5`, `Eb3`, `C-1`)?
pub fn note(tok: &str) -> Option<f32> {
    let b = tok.as_bytes();
    let step = match b.first()? {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (acc, rest) = match b.get(1) {
        Some(b'#') => (1, &tok[2..]),
        Some(b'b') => (-1, &tok[2..]),
        _ => (0, &tok[1..]),
    };
    let oct: i32 = rest.parse().ok()?;
    if !(-1..=9).contains(&oct) || rest.starts_with('+') {
        return None;
    }
    let midi = (oct + 1) * 12 + step + acc;
    Some(midi_hz(midi as f32))
}

/// The frequency of a MIDI note number (69 = A4 = 440 Hz).
pub fn midi_hz(n: f32) -> f32 {
    440.0 * ((n - 69.0) / 12.0).exp2()
}

fn int(s: &str) -> Option<f32> {
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok().map(|v| v as f32)
}

fn decimal(s: &str) -> Option<f32> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (a, b) = digits.split_once('.').unwrap_or((digits, ""));
    // a digit always precedes the point (`0.5`, not `.5`)
    let ok = !a.is_empty()
        && a.bytes().all(|c| c.is_ascii_digit())
        && (b.is_empty() && !digits.ends_with('.')
            || b.bytes().all(|c| c.is_ascii_digit()) && !b.is_empty());
    if ok { s.parse().ok() } else { None }
}

fn one(tok: &str) -> Result<(Kind, f32), String> {
    if let Some(hz) = note(tok) {
        return Ok((Kind::Note, hz));
    }
    let num = |s: &str, k: Kind| -> Result<(Kind, f32), String> {
        int(s).map(|v| (k, v)).ok_or_else(|| bad(tok))
    };
    if let Some(s) = tok.strip_suffix("khz") {
        return decimal(s)
            .map(|v| (Kind::Freq, v * 1000.0))
            .ok_or_else(|| bad(tok));
    }
    if let Some(s) = tok.strip_suffix("hz") {
        return decimal(s).map(|v| (Kind::Freq, v)).ok_or_else(|| bad(tok));
    }
    if let Some(s) = tok.strip_suffix("ms") {
        return num(s, Kind::Time).map(|(k, v)| (k, v / 1000.0));
    }
    if let Some(s) = tok.strip_suffix("st") {
        return num(s, Kind::Semis);
    }
    if let Some(s) = tok.strip_suffix('s') {
        return num(s, Kind::Time);
    }
    if let Some(s) = tok.strip_suffix('c') {
        return num(s, Kind::Cents);
    }
    if let Some(s) = tok.strip_suffix('%') {
        return num(s, Kind::Percent).map(|(k, v)| (k, v / 100.0));
    }
    if let Some(v) = int(tok) {
        return Ok((Kind::Int, v));
    }
    if tok.contains('.') {
        return decimal(tok)
            .map(|v| (Kind::Ratio, v))
            .ok_or_else(|| bad(tok));
    }
    Err(bad(tok))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms() {
        assert_eq!(parse("440hz").unwrap(), Var::fixed(Kind::Freq, 440.0));
        assert_eq!(parse("2.5khz").unwrap(), Var::fixed(Kind::Freq, 2500.0));
        assert_eq!(parse("A4").unwrap(), Var::fixed(Kind::Note, 440.0));
        assert!((parse("C5").unwrap().lo - 523.25).abs() < 0.01);
        assert!((parse("Eb3").unwrap().lo - 155.56).abs() < 0.01);
        assert!((parse("C#5").unwrap().lo - 554.37).abs() < 0.01);
        assert_eq!(parse("+7st").unwrap(), Var::fixed(Kind::Semis, 7.0));
        assert_eq!(parse("-12st").unwrap(), Var::fixed(Kind::Semis, -12.0));
        assert_eq!(parse("20c").unwrap(), Var::fixed(Kind::Cents, 20.0));
        assert_eq!(parse("1.4").unwrap(), Var::fixed(Kind::Ratio, 1.4));
        assert_eq!(parse("45%").unwrap(), Var::fixed(Kind::Percent, 0.45));
        assert_eq!(parse("40ms").unwrap(), Var::fixed(Kind::Time, 0.04));
        assert_eq!(parse("2s").unwrap(), Var::fixed(Kind::Time, 2.0));
        assert_eq!(parse("3").unwrap(), Var::fixed(Kind::Int, 3.0));
    }

    #[test]
    fn ranges() {
        let r = parse("95..110hz").unwrap();
        assert_eq!((r.kind, r.lo, r.hi), (Kind::Freq, 95.0, 110.0));
        let r = parse("-80..80%").unwrap();
        assert_eq!((r.kind, r.lo, r.hi), (Kind::Percent, -0.8, 0.8));
        let r = parse("2s..9s").unwrap();
        assert_eq!((r.kind, r.lo, r.hi), (Kind::Time, 2.0, 9.0));
        assert!(parse("2s..9hz").is_err());
    }

    #[test]
    fn rejects() {
        for t in [".5", "5.", "1.5ms", "1.5%", "hz", "H4", "0.5st", "SFX.STEP"] {
            assert!(parse(t).is_err(), "{t}");
        }
    }

    #[test]
    fn a_decimal_range_shares_its_unit() {
        let v = parse("5.5..6.5hz").unwrap();
        assert_eq!((v.kind, v.lo, v.hi), (Kind::Freq, 5.5, 6.5));
        let r = parse("0.5..1.4").unwrap();
        assert_eq!((r.kind, r.lo, r.hi), (Kind::Ratio, 0.5, 1.4));
    }
}
