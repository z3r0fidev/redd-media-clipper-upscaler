//! Time values (`Ts`, microseconds) and the user-facing timestamp grammar (FR-002).
//!
//! Accepted positions: `90`, `90.5`, `1:30`, `01:30.5`, `00:01:30.500`, `00:01:30,500`,
//! `1h2m3.5s`, `500ms`. Durations are written with a leading `+`. `end` means end of media.
//! Feature 006 adds SMPTE timecode (`01:00:10:12`, drop-frame `00:09:59;28`) and frame numbers
//! (`1234f`) through `TimeRef`/`EndRef`; they resolve against a source
//! (specs/006-cut-lists/contracts/time-grammar.md).

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

const US_PER_SEC: i64 = 1_000_000;

/// A non-negative time value, held in microseconds; serialized as a number of seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, type = "number"))]
pub struct Ts(i64);

impl Ts {
    pub const ZERO: Ts = Ts(0);

    pub const fn from_micros(us: i64) -> Ts {
        Ts(us)
    }

    pub fn from_secs_f64(secs: f64) -> Ts {
        Ts((secs * US_PER_SEC as f64).round() as i64)
    }

    pub const fn as_micros(self) -> i64 {
        self.0
    }

    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / US_PER_SEC as f64
    }

    /// Parses a clock position (no `+`, no `end`). Timecode and frame numbers are refused here:
    /// they need a source (use `TimeRef::parse`).
    pub fn parse(text: &str) -> Result<Ts, TimeError> {
        match TimeRef::parse(text)? {
            TimeRef::Clock(t) => Ok(t),
            _ => Err(TimeError::new(text, NEEDS_SOURCE)),
        }
    }

    pub fn saturating_sub(self, other: Ts) -> Ts {
        Ts(self.0.saturating_sub(other.0).max(0))
    }

    /// `HH:MM:SS.mmm` (rounded to milliseconds).
    pub fn display(self) -> String {
        let (h, m, s, ms) = self.hms_millis();
        format!("{h:02}:{m:02}:{s:02}.{ms:03}")
    }

    /// `HH-MM-SS.mmm`, safe for file names on every platform.
    pub fn filename(self) -> String {
        let (h, m, s, ms) = self.hms_millis();
        format!("{h:02}-{m:02}-{s:02}.{ms:03}")
    }

    /// Seconds with microsecond precision, as ffmpeg's `-ss`/`-t` expect.
    pub fn ffmpeg(self) -> String {
        format!("{}.{:06}", self.0 / US_PER_SEC, self.0 % US_PER_SEC)
    }

    fn hms_millis(self) -> (i64, i64, i64, i64) {
        // Saturating: a hostile chapter time can be i64::MAX (security review 006 M1).
        let total_ms = self.0.saturating_add(500) / 1000;
        let ms = total_ms % 1000;
        let total_s = total_ms / 1000;
        (total_s / 3600, (total_s / 60) % 60, total_s % 60, ms)
    }
}

impl std::ops::Add for Ts {
    type Output = Ts;
    // Saturating: times read from a hostile file can be absurd, and must not wrap (T059 review).
    fn add(self, rhs: Ts) -> Ts {
        Ts(self.0.saturating_add(rhs.0))
    }
}

impl std::ops::Sub for Ts {
    type Output = Ts;
    fn sub(self, rhs: Ts) -> Ts {
        Ts(self.0.saturating_sub(rhs.0))
    }
}

impl fmt::Display for Ts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

/// Serialized as seconds (number) in all JSON output.
impl Serialize for Ts {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_f64(self.as_secs_f64())
    }
}

/// Accepts a number of seconds or a time string.
impl<'de> Deserialize<'de> for Ts {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Ts, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Num(f64),
            Str(String),
        }
        match Raw::deserialize(d)? {
            Raw::Num(n) if n.is_finite() && n >= 0.0 => Ok(Ts::from_secs_f64(n)),
            Raw::Num(n) => Err(serde::de::Error::custom(format!("invalid time {n}"))),
            Raw::Str(s) => Ts::parse(&s).map_err(serde::de::Error::custom),
        }
    }
}

/// How a clip's end is specified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndSpec {
    At(Ts),
    Duration(Ts),
    EndOfMedia,
}

impl EndSpec {
    /// Parses `end`, `+<time>` (duration) or a position.
    pub fn parse(text: &str) -> Result<EndSpec, TimeError> {
        let s = text.trim();
        if s.eq_ignore_ascii_case("end") {
            Ok(EndSpec::EndOfMedia)
        } else if let Some(rest) = s.strip_prefix('+') {
            Ts::parse(rest).map(EndSpec::Duration)
        } else {
            Ts::parse(s).map(EndSpec::At)
        }
    }
}

/// An SMPTE timecode as written: `HH:MM:SS:FF` (non-drop-frame) or `HH:MM:SS;FF` (drop-frame).
/// Field ranges are checked when parsed; the frames field is checked against the source's rate
/// when resolved (research R1). The text as written is kept for display but is not part of
/// equality, so `1:0:0:0` equals `01:00:00:00`.
#[derive(Debug, Clone)]
pub struct Timecode {
    pub hours: u8,
    pub minutes: u8,
    pub seconds: u8,
    pub frames: u16,
    pub drop: bool,
    text: String,
}

impl Timecode {
    /// The text as the user wrote it (trimmed).
    pub fn written(&self) -> &str {
        &self.text
    }

    /// A timecode from its fields, written `HH:MM:SS:FF` (`;` before the frames when `drop`).
    pub fn from_parts(hours: u8, minutes: u8, seconds: u8, frames: u16, drop: bool) -> Timecode {
        let sep = if drop { ';' } else { ':' };
        let text = format!("{hours:02}:{minutes:02}:{seconds:02}{sep}{frames:02}");
        Timecode { hours, minutes, seconds, frames, drop, text }
    }

    /// Parses timecode, or `None` when the text isn't timecode-shaped (four all-digit fields
    /// separated by `:` or `;`, or any `;`), so the caller falls back to the clock grammar.
    fn parse(input: &str, s: &str) -> Option<Result<Timecode, TimeError>> {
        if !s.bytes().all(|b| b.is_ascii_digit() || b == b':' || b == b';') {
            return s.contains(';').then(|| Err(TimeError::new(input, SEMICOLON)));
        }
        let fields: Vec<&str> = s.split([':', ';']).collect();
        let semis = s.bytes().filter(|&b| b == b';').count();
        if fields.len() != 4 {
            return (semis > 0).then(|| Err(TimeError::new(input, SEMICOLON)));
        }
        let drop = match semis {
            0 => false,
            1 if s.rfind(';') > s.rfind(':') => true,
            _ => return Some(Err(TimeError::new(input, SEMICOLON))),
        };
        let field = |f: &str, max_len: usize| -> Result<u16, TimeError> {
            if f.is_empty() || f.len() > max_len {
                return Err(TimeError::new(input, "timecode fields are HH:MM:SS:FF, two digits each"));
            }
            f.parse().map_err(|_| TimeError::new(input, "timecode fields are HH:MM:SS:FF, two digits each"))
        };
        let parsed = (|| {
            let h = field(fields[0], 2)?;
            let m = field(fields[1], 2)?;
            let sec = field(fields[2], 2)?;
            let fr = field(fields[3], 3)?;
            if h > 23 {
                return Err(TimeError::new(input, "timecode hours are 00 to 23"));
            }
            if m > 59 || sec > 59 {
                return Err(TimeError::new(input, "timecode minutes and seconds are 00 to 59"));
            }
            Ok(Timecode {
                hours: h as u8,
                minutes: m as u8,
                seconds: sec as u8,
                frames: fr,
                drop,
                text: s.to_owned(),
            })
        })();
        Some(parsed)
    }
}

impl PartialEq for Timecode {
    fn eq(&self, o: &Self) -> bool {
        (self.hours, self.minutes, self.seconds, self.frames, self.drop)
            == (o.hours, o.minutes, o.seconds, o.frames, o.drop)
    }
}

impl Eq for Timecode {}

impl fmt::Display for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sep = if self.drop { ';' } else { ':' };
        write!(f, "{:02}:{:02}:{:02}{sep}{:02}", self.hours, self.minutes, self.seconds, self.frames)
    }
}

const SEMICOLON: &str = "`;` is allowed only before the frames of drop-frame timecode (HH:MM:SS;FF)";
const FRAME_FORM: &str = "frame numbers are whole numbers followed by `f`, like 1234f";
const NEEDS_SOURCE: &str = "timecode and frame numbers need a source";

/// Largest frame number accepted (about 10 days at 120 fps); larger numbers are refused rather
/// than wrapped.
const MAX_FRAME: u64 = 99_999_999;

/// A position as written (feature 006): a clock time, SMPTE timecode, or a 0-based frame number.
/// Clock times resolve on their own; timecode and frames are resolved against one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeRef {
    Clock(Ts),
    Timecode(Timecode),
    Frame(u64),
}

impl TimeRef {
    /// Parses a position (no `+`, no `end`). Text valid before 006 gives `Clock` with the same
    /// value (FR-005).
    pub fn parse(text: &str) -> Result<TimeRef, TimeError> {
        let s = text.trim();
        if s.contains(['f', 'F']) {
            return parse_frame(text, s).map(TimeRef::Frame);
        }
        if let Some(tc) = Timecode::parse(text, s) {
            return tc.map(TimeRef::Timecode);
        }
        parse_clock_time(text).map(TimeRef::Clock)
    }

    /// The clock time, when this is one.
    pub fn as_clock(&self) -> Option<Ts> {
        match self {
            TimeRef::Clock(t) => Some(*t),
            _ => None,
        }
    }

    /// The original text of a timecode or frame number, for the dry run and the manifest
    /// writers; `None` for a clock time (written as seconds, as before).
    pub fn written(&self) -> Option<String> {
        match self {
            TimeRef::Clock(_) => None,
            TimeRef::Timecode(tc) => Some(tc.written().to_owned()),
            TimeRef::Frame(n) => Some(format!("{n}f")),
        }
    }
}

/// A clock time equals the same `Ts` (comparisons in code and tests written before 006).
impl PartialEq<Ts> for TimeRef {
    fn eq(&self, t: &Ts) -> bool {
        self.as_clock() == Some(*t)
    }
}

impl From<Ts> for TimeRef {
    fn from(t: Ts) -> Self {
        TimeRef::Clock(t)
    }
}

/// How a clip's end is specified (feature 006: `EndSpec` with timecode and frames).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndRef {
    At(TimeRef),
    /// A length. Timecode or frames here count frames; the start timecode is not subtracted.
    Duration(TimeRef),
    EndOfMedia,
}

impl EndRef {
    /// Parses `end`, `+<time>` (duration) or a position.
    pub fn parse(text: &str) -> Result<EndRef, TimeError> {
        let s = text.trim();
        if s.eq_ignore_ascii_case("end") {
            Ok(EndRef::EndOfMedia)
        } else if let Some(rest) = s.strip_prefix('+') {
            TimeRef::parse(rest).map(EndRef::Duration)
        } else {
            TimeRef::parse(s).map(EndRef::At)
        }
    }

    /// The original text of a timecode or frame end (`+` for a duration), as `TimeRef::written`.
    pub fn written(&self) -> Option<String> {
        match self {
            EndRef::At(t) => t.written(),
            EndRef::Duration(t) => t.written().map(|w| format!("+{w}")),
            EndRef::EndOfMedia => None,
        }
    }
}

/// An end of clock times equals the same `EndSpec`.
impl PartialEq<EndSpec> for EndRef {
    fn eq(&self, e: &EndSpec) -> bool {
        match (self, e) {
            (EndRef::At(a), EndSpec::At(b)) | (EndRef::Duration(a), EndSpec::Duration(b)) => a == b,
            (EndRef::EndOfMedia, EndSpec::EndOfMedia) => true,
            _ => false,
        }
    }
}

impl From<EndSpec> for EndRef {
    fn from(e: EndSpec) -> Self {
        match e {
            EndSpec::At(t) => EndRef::At(TimeRef::Clock(t)),
            EndSpec::Duration(t) => EndRef::Duration(TimeRef::Clock(t)),
            EndSpec::EndOfMedia => EndRef::EndOfMedia,
        }
    }
}

/// `1234f` → 1234. Any other text containing `f` is an error: no other time form uses the
/// letter, so this message is the useful one.
fn parse_frame(input: &str, s: &str) -> Result<u64, TimeError> {
    let digits = s.strip_suffix('f').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    let digits = digits.ok_or_else(|| TimeError::new(input, FRAME_FORM))?;
    match digits.parse::<u64>() {
        Ok(n) if n <= MAX_FRAME => Ok(n),
        _ => Err(TimeError::new(input, "frame number is too large")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid time \"{input}\": {reason}")]
pub struct TimeError {
    pub input: String,
    pub reason: &'static str,
}

impl TimeError {
    fn new(input: &str, reason: &'static str) -> Self {
        // The text can come from a third-party cut list: no escapes reach the terminal.
        TimeError { input: crate::cutlist::display_safe(input).into_owned(), reason }
    }
}

/// The clock grammar valid before 006 (FR-002): seconds, clock times and units.
fn parse_clock_time(text: &str) -> Result<Ts, TimeError> {
    let s = text.trim();
    if s.is_empty() {
        return Err(TimeError::new(text, "empty time"));
    }
    if s.starts_with('-') {
        return Err(TimeError::new(text, "negative times are not allowed"));
    }
    let bad = || TimeError::new(text, "expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s");
    if s.contains(':') {
        parse_clock(s).ok_or_else(bad)
    } else if s.chars().any(|c| c.is_ascii_alphabetic()) {
        parse_units(s).ok_or_else(bad)
    } else {
        parse_decimal(s, '.').map(Ts).ok_or_else(bad)
    }
}

/// `digits[<sep>digits]` → microseconds. At most 6 fractional digits.
fn parse_decimal(s: &str, sep: char) -> Option<i64> {
    let (int, frac) = match s.split_once(sep) {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    if int.is_empty() || !int.bytes().all(|b| b.is_ascii_digit()) || int.len() > 12 {
        return None;
    }
    let mut us = int.parse::<i64>().ok()?.checked_mul(US_PER_SEC)?;
    if let Some(f) = frac {
        if f.is_empty() || f.len() > 6 || !f.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let padded = format!("{f:0<6}");
        us += padded.parse::<i64>().ok()?;
    }
    Some(us)
}

fn parse_clock(s: &str) -> Option<Ts> {
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let (secs_part, rest) = parts.split_last()?;
    // Seconds field: 1-2 integer digits, optional '.' or ',' fraction.
    let sep = if secs_part.contains(',') { ',' } else { '.' };
    let sec_int = secs_part.split(sep).next()?;
    if sec_int.is_empty() || sec_int.len() > 2 {
        return None;
    }
    let sec_us = parse_decimal(secs_part, sep)?;
    if sec_us >= 60 * US_PER_SEC {
        return None;
    }
    let mut total = sec_us;
    for (i, field) in rest.iter().rev().enumerate() {
        let leading = i == rest.len() - 1;
        if field.is_empty() || !field.bytes().all(|b| b.is_ascii_digit()) || field.len() > 9 {
            return None;
        }
        if !leading && field.len() > 2 {
            return None;
        }
        let v: i64 = field.parse().ok()?;
        if !leading && v >= 60 {
            return None;
        }
        let unit = if i == 0 { 60 } else { 3600 };
        total = total.checked_add(v.checked_mul(unit * US_PER_SEC)?)?;
    }
    Some(Ts(total))
}

/// `1h2m3.5s`, `90s`, `500ms`: units in descending order, each at most once.
fn parse_units(s: &str) -> Option<Ts> {
    const UNITS: [(&str, i64); 4] =
        [("h", 3600 * US_PER_SEC), ("m", 60 * US_PER_SEC), ("s", US_PER_SEC), ("ms", 1000)];
    let mut rest = s;
    let mut total: i64 = 0;
    let mut next_unit = 0;
    while !rest.is_empty() {
        let num_len = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        let (num, tail) = rest.split_at(num_len);
        if num.is_empty() {
            return None;
        }
        let unit_len = tail.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(tail.len());
        let (unit, tail) = tail.split_at(unit_len);
        let idx = UNITS.iter().position(|(u, _)| *u == unit)?;
        if idx < next_unit {
            return None;
        }
        next_unit = idx + 1;
        // value in microseconds-of-a-second, scaled by the unit
        let v_us = parse_decimal(num, '.')?;
        let scaled = (v_us as i128 * UNITS[idx].1 as i128) / US_PER_SEC as i128;
        total = total.checked_add(i64::try_from(scaled).ok()?)?;
        rest = tail;
    }
    Some(Ts(total))
}

#[cfg(test)]
mod tests {
    /// Security review 006 US2 L3: an invalid time from a cut list is echoed without escapes.
    #[test]
    fn errors_echo_the_input_without_escapes() {
        let e = super::TimeRef::parse("\u{1b}[2J12x").unwrap_err().to_string();
        assert!(!e.contains('\u{1b}') && e.contains("12x"), "{e:?}");
    }

    /// Security review 006 M1: a hostile chapter time formats without overflowing.
    #[test]
    fn the_largest_time_formats_without_overflow() {
        let t = super::Ts::from_micros(i64::MAX);
        assert!(!t.to_string().starts_with('-'), "{t}");
        assert!(!t.filename().starts_with('-'));
    }

    use super::*;

    fn us(s: f64) -> Ts {
        Ts::from_secs_f64(s)
    }

    #[test]
    fn parses_valid_positions() {
        let cases: &[(&str, f64)] = &[
            ("0", 0.0),
            ("90", 90.0),
            ("90.5", 90.5),
            ("90.123456", 90.123456),
            (" 7 ", 7.0),
            ("1:30", 90.0),
            ("01:30", 90.0),
            ("1:30.5", 90.5),
            ("01:30,5", 90.5),
            ("00:01:30", 90.0),
            ("00:01:30.500", 90.5),
            ("00:01:30.50", 90.5),
            ("00:01:30,500", 90.5),
            ("1:00:00", 3600.0),
            ("90:00", 5400.0),
            ("100:00:00", 360000.0),
            ("0:0", 0.0),
            ("0:05", 5.0),
            ("1:2:3", 3723.0),
            ("1h", 3600.0),
            ("2m", 120.0),
            ("1m30s", 90.0),
            ("1h2m3.5s", 3723.5),
            ("1h30s", 3630.0),
            ("90s", 90.0),
            ("1.5m", 90.0),
            ("500ms", 0.5),
            ("1s500ms", 1.5),
            ("0.000001", 0.000001),
        ];
        for (input, secs) in cases {
            assert_eq!(Ts::parse(input), Ok(us(*secs)), "input {input:?}");
        }
    }

    #[test]
    fn rejects_malformed_positions() {
        let cases = [
            "",
            " ",
            "-1",
            "-0:30",
            "abc",
            "1:7x",
            "1:75",
            "1:60",
            "01:60:00",
            "1:2:3:4",
            ":30",
            "1:",
            "1::2",
            "1.2.3",
            "1e3",
            "90,5",
            "1.1234567",
            "0x10",
            "1m1h",
            "1s1s",
            "5 s",
            "1:30.",
            "1:123",
            "1,5:00",
            "1q",
            "m",
            "inf",
            "NaN",
            "１２",
        ];
        for input in cases {
            assert!(Ts::parse(input).is_err(), "input {input:?} should be rejected");
        }
    }

    #[test]
    fn parses_end_specs() {
        assert_eq!(EndSpec::parse("end"), Ok(EndSpec::EndOfMedia));
        assert_eq!(EndSpec::parse("END"), Ok(EndSpec::EndOfMedia));
        assert_eq!(EndSpec::parse("+15"), Ok(EndSpec::Duration(us(15.0))));
        assert_eq!(EndSpec::parse("+1:00"), Ok(EndSpec::Duration(us(60.0))));
        assert_eq!(EndSpec::parse("2:00"), Ok(EndSpec::At(us(120.0))));
        assert!(EndSpec::parse("+").is_err());
        assert!(EndSpec::parse("++1").is_err());
        assert!(EndSpec::parse("+-1").is_err());
    }

    #[test]
    fn formats() {
        let t = us(3723.4567);
        assert_eq!(t.display(), "01:02:03.457");
        assert_eq!(t.filename(), "01-02-03.457");
        assert_eq!(t.ffmpeg(), "3723.456700");
        assert_eq!(Ts::ZERO.ffmpeg(), "0.000000");
        assert_eq!(us(59.9996).display(), "00:01:00.000");
    }

    fn tc(h: u8, m: u8, s: u8, f: u16, drop: bool) -> TimeRef {
        let sep = if drop { ';' } else { ':' };
        TimeRef::Timecode(Timecode {
            hours: h,
            minutes: m,
            seconds: s,
            frames: f,
            drop,
            text: format!("{h:02}:{m:02}:{s:02}{sep}{f:02}"),
        })
    }

    /// FR-005: every form valid before 006 parses to the same clock value through `TimeRef`.
    #[test]
    fn time_ref_keeps_every_clock_form() {
        let cases = [
            "0",
            "90",
            "90.5",
            "1:30",
            "01:30,5",
            "00:01:30.500",
            "00:01:30,500",
            "1:2:3",
            "100:00:00",
            "1h2m3.5s",
            "500ms",
            "1.5m",
            "0.000001",
        ];
        for input in cases {
            assert_eq!(TimeRef::parse(input), Ok(TimeRef::Clock(Ts::parse(input).unwrap())), "{input:?}");
        }
        // Clarification 2: a two-digit fraction after three fields is a fraction, not frames.
        assert_eq!(TimeRef::parse("00:01:30.50"), Ok(TimeRef::Clock(us(90.5))));
        assert_eq!(EndRef::parse("end"), Ok(EndRef::EndOfMedia));
        assert_eq!(EndRef::parse("+15"), Ok(EndRef::Duration(TimeRef::Clock(us(15.0)))));
        assert_eq!(EndRef::parse("2:00"), Ok(EndRef::At(TimeRef::Clock(us(120.0)))));
        for spec in ["end", "+1:00", "90.5"] {
            assert_eq!(EndRef::parse(spec), Ok(EndRef::from(EndSpec::parse(spec).unwrap())));
        }
    }

    #[test]
    fn parses_timecode_and_frames() {
        assert_eq!(TimeRef::parse("01:00:10:12"), Ok(tc(1, 0, 10, 12, false)));
        assert_eq!(TimeRef::parse(" 00:09:59;28 "), Ok(tc(0, 9, 59, 28, true)));
        assert_eq!(TimeRef::parse("23:59:59:29"), Ok(tc(23, 59, 59, 29, false)));
        assert_eq!(TimeRef::parse("1234f"), Ok(TimeRef::Frame(1234)));
        assert_eq!(TimeRef::parse("0f"), Ok(TimeRef::Frame(0)));
        assert_eq!(EndRef::parse("+150f"), Ok(EndRef::Duration(TimeRef::Frame(150))));
        assert_eq!(EndRef::parse("+00:00:05:00"), Ok(EndRef::Duration(tc(0, 0, 5, 0, false))));
        assert_eq!(EndRef::parse("00:00:20;00"), Ok(EndRef::At(tc(0, 0, 20, 0, true))));
    }

    #[test]
    fn rejects_bad_timecode_and_frames_with_reasons() {
        let cases: &[(&str, &str)] = &[
            ("00:61:00:00", "minutes and seconds"),
            ("00:00:60:00", "minutes and seconds"),
            ("24:00:00:00", "hours"),
            ("00;00:10:12", "`;`"),
            ("00:00:10;12;3", "`;`"),
            ("00:00;10:12", "`;`"),
            ("10;12", "`;`"),
            ("00:00:10;1.5", "`;`"),
            ("000:00:10:12", "two digits"),
            ("00:00:10:1234", "two digits"),
            ("00::10:12", "two digits"),
            ("12.5f", "whole numbers"),
            ("-5f", "whole numbers"),
            ("f12", "whole numbers"),
            ("1h2f", "whole numbers"),
            ("f", "whole numbers"),
            ("12F", "whole numbers"),
            ("999999999999999999999f", "too large"),
        ];
        for (input, reason) in cases {
            let e = TimeRef::parse(input).expect_err(input);
            assert!(e.reason.contains(reason), "{input:?}: {}", e.reason);
            assert!(e.to_string().contains(input.trim()), "{input:?}: {e}");
        }
    }

    #[test]
    fn timecode_text_is_kept_but_not_compared() {
        let a = TimeRef::parse("1:0:0:0").unwrap();
        let b = TimeRef::parse("01:00:00:00").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.written().as_deref(), Some("1:0:0:0"));
        assert_eq!(b.written().as_deref(), Some("01:00:00:00"));
        assert_eq!(TimeRef::parse("42f").unwrap().written().as_deref(), Some("42f"));
        assert_eq!(TimeRef::parse("1:30").unwrap().written(), None);
        assert_eq!(EndRef::parse("+150f").unwrap().written().as_deref(), Some("+150f"));
        assert_eq!(EndRef::parse("end").unwrap().written(), None);
        let TimeRef::Timecode(t) = TimeRef::parse("1:2:3;4").unwrap() else { panic!() };
        assert_eq!(t.to_string(), "01:02:03;04");
    }

    /// The old parsers refuse the new forms with a reason, instead of a generic grammar error.
    #[test]
    fn clock_parsers_say_timecode_needs_a_source() {
        for input in ["01:00:10:12", "00:09:59;28", "1234f"] {
            assert_eq!(Ts::parse(input).unwrap_err().reason, NEEDS_SOURCE, "{input:?}");
        }
        assert_eq!(EndSpec::parse("+150f").unwrap_err().reason, NEEDS_SOURCE);
        assert!(serde_json::from_str::<Ts>("\"00:00:01:00\"").is_err());
    }

    #[test]
    fn serde_round_trip() {
        assert_eq!(serde_json::to_string(&us(1.5)).unwrap(), "1.5");
        let a: Ts = serde_json::from_str("\"1:30\"").unwrap();
        let b: Ts = serde_json::from_str("90").unwrap();
        assert_eq!(a, b);
        assert!(serde_json::from_str::<Ts>("-1").is_err());
        assert!(serde_json::from_str::<Ts>("\"x\"").is_err());
    }
}
