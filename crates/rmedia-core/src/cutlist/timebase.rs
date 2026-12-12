//! Resolving timecode and frame numbers against one source: frame rate, drop-frame arithmetic,
//! start timecode and variable-frame-rate frame times (research R1–R3).

use crate::probe::MediaInfo;
use crate::request::StartTimecode;
use crate::time::{TimeRef, Timecode, Ts};

/// What a source contributes to resolving timecode and frame numbers (data-model.md › TimeBase).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeBase {
    /// The frame rate (num, den); `None` without a video stream.
    pub rate: Option<(u32, u32)>,
    /// Timecode frames per second: the rate rounded (30 for 29.97).
    pub nominal: Option<u32>,
    /// The rate is 29.97 or 59.94, where drop-frame timecode exists.
    pub drop_allowed: bool,
    /// The start timecode in effect (`--start-timecode`, else the file's tag), or why the tag
    /// can't be used; an error only when a timecode is resolved (research R2).
    pub start: Result<Option<Timecode>, String>,
    /// Frame numbers need the real frame times ([`crate::smart::keyframes::frame_times_until`]).
    pub vfr: bool,
}

/// A time resolved against a source: the exact start of the frame, rounded down to the
/// microsecond, with the frame number and the text as written when it wasn't a clock time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTime {
    pub at: Ts,
    pub frame: Option<u64>,
    pub written: Option<String>,
}

/// Why a timecode or frame number has no time in a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveError(pub String);

impl std::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ResolveError {}

/// Rates that timecode treats specially, snapped to when a stored rate is within 0.05% of them
/// (containers store 29.97 as rounded time bases; 30/1 is 0.1% away and stays 30).
const SNAP: [(u32, u32); 5] = [(24000, 1001), (30000, 1001), (48000, 1001), (60000, 1001), (120000, 1001)];

/// The rate timecode and frames count with, from ffprobe's `r_frame_rate` (`base`) and
/// `avg_frame_rate` (`avg`), both snapped first. The base rate when the two agree within 0.05%
/// (constant frame rate); otherwise the average. So a 29.97 video whose base rate reads 30/1
/// counts at 29.97 (the two are 0.1% apart), while a 30 fps one whose average reads 29.99 (a
/// dropped frame, a rounded duration) stays at 30 (senior review 006 US2 H1).
pub fn choose_rate(base: Option<(u32, u32)>, avg: Option<(u32, u32)>) -> Option<(u32, u32)> {
    match (reduce(base).map(snap), reduce(avg).map(snap)) {
        (Some(b), Some(a)) => {
            let ratio = (f64::from(b.0) * f64::from(a.1)) / (f64::from(b.1) * f64::from(a.0));
            Some(if b == a || (ratio - 1.0).abs() < 0.0005 { b } else { a })
        }
        (b, a) => a.or(b),
    }
}

fn snap(rate: (u32, u32)) -> (u32, u32) {
    let r = f64::from(rate.0) / f64::from(rate.1);
    SNAP.into_iter()
        .find(|&(n, d)| {
            let s = f64::from(n) / f64::from(d);
            (r / s - 1.0).abs() < 0.0005
        })
        .unwrap_or(rate)
}

fn reduce(rate: Option<(u32, u32)>) -> Option<(u32, u32)> {
    rate.filter(|&(n, d)| n > 0 && d > 0)
}

impl TimeBase {
    /// A time base from its parts (the rate snapped as research R1 says).
    pub fn new(rate: Option<(u32, u32)>, vfr: bool, start: Result<Option<Timecode>, String>) -> TimeBase {
        let rate = reduce(rate).map(snap);
        let nominal = rate.map(|(n, d)| ((f64::from(n) / f64::from(d)).round() as u32).max(1));
        let drop_allowed = matches!(rate, Some((30000, 1001) | (60000, 1001)));
        TimeBase { rate, nominal, drop_allowed, start, vfr }
    }

    /// The time base of a probed source. The rate is `r_frame_rate` when it matches the average
    /// within 0.1% (constant frame rate), otherwise the average. `start` overrides the file's tag.
    pub fn from_probe(media: &MediaInfo, start: Option<&StartTimecode>) -> TimeBase {
        let video = media.first_video();
        let rate = video.and_then(|v| choose_rate(v.r_frame_rate, v.frame_rate));
        let start = match start {
            Some(StartTimecode::Tc(t)) => Ok(Some(t.clone())),
            Some(StartTimecode::Ignore) => Ok(None),
            None => match media.timecode_tag.as_deref().map(str::trim) {
                None | Some("") => Ok(None),
                Some(tag) => match TimeRef::parse(tag) {
                    Ok(TimeRef::Timecode(t)) => Ok(Some(t)),
                    _ => Err(format!(
                        "the video's start timecode \"{}\" isn't valid timecode; use --start-timecode to set one, or none",
                        crate::cutlist::display_safe(tag)
                    )),
                },
            },
        };
        TimeBase::new(rate, video.is_some_and(|v| v.is_vfr()), start)
    }

    fn rate(&self) -> Result<((u32, u32), u32), ResolveError> {
        match (self.rate, self.nominal) {
            (Some(r), Some(n)) => Ok((r, n)),
            _ => Err(ResolveError(
                "the file has no video stream, so timecode and frame numbers have no frames to count".into(),
            )),
        }
    }

    /// The start of frame `n` at a constant rate, rounded down to the microsecond.
    pub fn frame_time(&self, n: u64) -> Result<Ts, ResolveError> {
        let ((num, den), _) = self.rate()?;
        let us = i128::from(n) * i128::from(den) * 1_000_000 / i128::from(num);
        i64::try_from(us).map(Ts::from_micros).map_err(|_| ResolveError(format!("frame {n} is too far in")))
    }
    /// Whether `r` is timecode before the video's start timecode (an EDL from another timeline:
    /// research R4, senior review 006 US3 M3).
    pub fn before_start(&self, r: &TimeRef) -> bool {
        let (TimeRef::Timecode(tc), Ok(Some(start)), Some(nominal)) = (r, &self.start, self.nominal) else {
            return false;
        };
        if tc.drop != start.drop {
            return false; // a mismatch, not an earlier timeline: `mismatch` says so
        }
        matches!((tc.to_frame(nominal), start.to_frame(nominal)), (Ok(n), Ok(s)) if n < s)
    }

    /// Why a timecode position can't be counted from the video's start timecode: one is
    /// drop-frame and the other isn't, so their labels aren't the same count (senior review 006
    /// T064 M1). `None` when they agree, or when there is no start timecode.
    pub fn mismatch(&self, tc: &Timecode) -> Option<String> {
        let Ok(Some(start)) = &self.start else { return None };
        if tc.drop == start.drop {
            return None;
        }
        let kind = |drop: bool| if drop { "drop-frame" } else { "non-drop-frame" };
        Some(format!(
            "{tc} is {} timecode but the video's start timecode {start} is {}: write it with '{}' before the frames, or set the start with --start-timecode",
            kind(tc.drop),
            kind(start.drop),
            if start.drop { ';' } else { ':' }
        ))
    }

    /// [`Self::mismatch`] for a whole EDL, whose `FCM` sets the flavour of every event.
    pub fn edl_mismatch(&self, drop: bool) -> Option<String> {
        let Ok(Some(start)) = &self.start else { return None };
        (drop != start.drop).then(|| {
            let (fcm, other) = if drop { ("DROP FRAME", "non-drop-frame") } else { ("NON-DROP FRAME", "drop-frame") };
            format!(
                "is FCM: {fcm}, but the video's start timecode {start} is {other}: export the EDL in {other}, or set the start with --start-timecode"
            )
        })
    }

    /// The frame count a timecode names, as a position (`position`: the start timecode is
    /// subtracted) or as a length.
    fn timecode_frames(&self, tc: &Timecode, position: bool) -> Result<u64, ResolveError> {
        let (_, nominal) = self.rate()?;
        let at = |t: &Timecode| -> Result<u64, ResolveError> {
            if t.drop && !self.drop_allowed {
                return Err(ResolveError(TimecodeError::NoDropFrame { nominal }.to_string()));
            }
            t.to_frame(nominal).map_err(|e| ResolveError(format!("{t}: {e}")))
        };
        let n = at(tc)?;
        if !position {
            return Ok(n);
        }
        let start = match &self.start {
            Ok(None) => return Ok(n),
            Ok(Some(s)) => s,
            Err(why) => return Err(ResolveError(why.clone())),
        };
        if let Some(why) = self.mismatch(tc) {
            return Err(ResolveError(why));
        }
        let s = at(start).map_err(|e| ResolveError(format!("the start timecode {start}: {e}")))?;
        n.checked_sub(s).ok_or_else(|| {
            ResolveError(format!("{tc} is before the video's start timecode {start} (use --start-timecode none to count from 00:00:00:00)"))
        })
    }

    /// The time of frame `n`: from the rate, or from `frame_times` (variable frame rate).
    fn time_of_frame(&self, n: u64, frame_times: Option<&[Ts]>) -> Result<Ts, ResolveError> {
        match frame_times.filter(|_| self.vfr) {
            Some(times) => times.get(n as usize).copied().ok_or_else(|| {
                ResolveError(format!(
                    "frame {n}f is past the last frame of the video ({} frames)",
                    times.len()
                ))
            }),
            None => self.frame_time(n),
        }
    }

    /// The frame number a reference names, if it names one (a timecode or `Nf` position).
    pub fn frame_of(&self, r: &TimeRef) -> Result<Option<u64>, ResolveError> {
        match r {
            TimeRef::Clock(_) => Ok(None),
            TimeRef::Frame(n) => self.rate().map(|_| Some(*n)),
            TimeRef::Timecode(tc) => self.timecode_frames(tc, true).map(Some),
        }
    }

    /// Resolves a position. `frame_times` holds the real frame times of a VFR source, read far
    /// enough for every frame this source's references name.
    pub fn resolve(&self, r: &TimeRef, frame_times: Option<&[Ts]>) -> Result<ResolvedTime, ResolveError> {
        match r {
            TimeRef::Clock(t) => Ok(ResolvedTime { at: *t, frame: None, written: None }),
            _ => {
                let n = self.frame_of(r)?.expect("a frame reference");
                let at = match r {
                    // Timecode counts nominal frames at the stream's rate, even when VFR (R3).
                    TimeRef::Timecode(_) => self.frame_time(n)?,
                    _ => self.time_of_frame(n, frame_times)?,
                };
                Ok(ResolvedTime { at, frame: Some(n), written: r.written() })
            }
        }
    }

    /// Resolves a length that starts at `start`. Timecode and frames count frames (the start
    /// timecode is not subtracted); the result is the end position.
    pub fn resolve_length(
        &self,
        r: &TimeRef,
        start: &ResolvedTime,
        frame_times: Option<&[Ts]>,
    ) -> Result<ResolvedTime, ResolveError> {
        let frames = match r {
            TimeRef::Clock(d) => return Ok(ResolvedTime { at: start.at + *d, frame: None, written: None }),
            TimeRef::Frame(n) => {
                self.rate()?;
                *n
            }
            // A length counts frames; drop-frame labels are positions (senior review 006 US2 M4).
            TimeRef::Timecode(tc) if tc.drop => {
                return Err(ResolveError(format!(
                    "{tc}: a length counts frames, so write it with ':' before the frames (drop-frame \
                     labels with ';' are positions)"
                )));
            }
            TimeRef::Timecode(tc) => self.timecode_frames(tc, false)?,
        };
        let written = r.written().map(|w| format!("+{w}"));
        let end_of =
            |k: u64| k.checked_add(frames).ok_or_else(|| ResolveError("the length is too long".into()));
        let (at, frame) = match (r, frame_times.filter(|_| self.vfr)) {
            // VFR, counted in real frames: from the first frame shown at or after the start.
            (TimeRef::Frame(_), Some(times)) => {
                let end = end_of(times.partition_point(|&t| t < start.at) as u64)?;
                (self.time_of_frame(end, Some(times))?, Some(end))
            }
            // Constant rate from a frame: exact frame times.
            _ if !self.vfr && start.frame.is_some() => {
                let end = end_of(start.frame.expect("checked"))?;
                (self.frame_time(end)?, Some(end))
            }
            // Otherwise the length at the (nominal) rate, added to the start.
            _ => (start.at + self.frame_time(frames)?, None),
        };
        Ok(ResolvedTime { at, frame, written })
    }

    /// The start timecode as written, for reports.
    pub fn start_written(&self) -> Option<String> {
        self.start.as_ref().ok().and_then(|s| s.as_ref()).map(|t| t.to_string())
    }
}

/// Frame labels dropped each minute (except every tenth) by drop-frame timecode at `nominal`
/// frames per second: 2 at 30, 4 at 60. `None` where drop-frame doesn't exist.
pub fn dropped_per_minute(nominal: u32) -> Option<u32> {
    match nominal {
        30 => Some(2),
        60 => Some(4),
        _ => None,
    }
}

/// Why a timecode has no frame at a rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimecodeError {
    /// The frame count is the nominal rate or more.
    FramesTooHigh { frames: u16, nominal: u32 },
    /// Drop-frame timecode at a rate that has none (only 29.97 and 59.94 do).
    NoDropFrame { nominal: u32 },
    /// A label drop-frame skips (`00:01:00;00` at 29.97).
    Skipped { dropped: u32 },
}

impl std::fmt::Display for TimecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TimecodeError::FramesTooHigh { frames, nominal } => {
                write!(
                    f,
                    "frame {frames} doesn't exist at {nominal} frames per second (00 to {:02})",
                    nominal - 1
                )
            }
            TimecodeError::NoDropFrame { nominal } => write!(
                f,
                "drop-frame timecode (with ';') exists only at 29.97 and 59.94 fps; this video counts {nominal} \
                 frames per second, so write ':' before the frames"
            ),
            TimecodeError::Skipped { dropped } => write!(
                f,
                "drop-frame timecode skips frames 00 to {:02} at the start of every minute except every tenth",
                dropped - 1
            ),
        }
    }
}

impl Timecode {
    /// The frame number this timecode names at `nominal` frames per second (research R1).
    pub fn to_frame(&self, nominal: u32) -> Result<u64, TimecodeError> {
        let frames = u32::from(self.frames);
        if frames >= nominal {
            return Err(TimecodeError::FramesTooHigh { frames: self.frames, nominal });
        }
        let (h, m, s) = (u64::from(self.hours), u64::from(self.minutes), u64::from(self.seconds));
        let labels = (3600 * h + 60 * m + s) * u64::from(nominal) + u64::from(frames);
        if !self.drop {
            return Ok(labels);
        }
        let d = dropped_per_minute(nominal).ok_or(TimecodeError::NoDropFrame { nominal })?;
        if s == 0 && frames < d && m % 10 != 0 {
            return Err(TimecodeError::Skipped { dropped: d });
        }
        let total_minutes = 60 * h + m;
        Ok(labels - u64::from(d) * (total_minutes - total_minutes / 10))
    }
}

/// The timecode label of frame `n` at `nominal` frames per second (research R1), wrapping at
/// 24 hours as timecode does.
pub fn frame_to_timecode(n: u64, nominal: u32, drop: bool) -> Timecode {
    let nom = u64::from(nominal);
    let labels = match dropped_per_minute(nominal).filter(|_| drop) {
        Some(d) => {
            let d = u64::from(d);
            let per_10min = nom * 600 - 9 * d;
            let per_min = nom * 60 - d;
            let (tens, r) = (n / per_10min, n % per_10min);
            n + 9 * d * tens + if r >= d { d * ((r - d) / per_min) } else { 0 }
        }
        None => n,
    };
    let frames = labels % nom;
    let secs = labels / nom;
    Timecode::from_parts(
        ((secs / 3600) % 24) as u8,
        ((secs / 60) % 60) as u8,
        (secs % 60) as u8,
        u16::try_from(frames).unwrap_or(u16::MAX),
        drop && dropped_per_minute(nominal).is_some(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tc(text: &str) -> Timecode {
        match TimeRef::parse(text).unwrap() {
            TimeRef::Timecode(t) => t,
            other => panic!("{text}: {other:?}"),
        }
    }

    /// Research R1's vectors.
    #[test]
    fn r1_vectors() {
        for (nominal, text, frame) in [
            (30, "00:00:59;29", 1799),
            (30, "00:01:00;02", 1800),
            (30, "00:01:00;04", 1802),
            (30, "00:09:59;29", 17981),
            (30, "00:10:00;00", 17982),
            (30, "01:00:00;00", 107892),
            (60, "00:01:00;04", 3600),
            (60, "00:10:00;00", 35964),
            (60, "01:00:00;00", 215784),
            (25, "00:00:10:12", 262),
        ] {
            let t = tc(text);
            assert_eq!(t.to_frame(nominal), Ok(frame), "{text} at {nominal}");
            assert_eq!(
                frame_to_timecode(frame, nominal, t.drop).to_string(),
                text,
                "frame {frame} at {nominal}"
            );
        }
    }

    #[test]
    fn non_drop_frame_at_every_nominal_rate() {
        for nominal in [24, 25, 30, 50, 60] {
            let t = tc("01:02:03:04");
            let want = (3600 + 2 * 60 + 3) * u64::from(nominal) + 4;
            assert_eq!(t.to_frame(nominal), Ok(want), "{nominal}");
            assert_eq!(frame_to_timecode(want, nominal, false).to_string(), "01:02:03:04");
            let last = format!("00:00:00:{:02}", nominal - 1);
            assert_eq!(tc(&last).to_frame(nominal), Ok(u64::from(nominal) - 1));
        }
    }

    #[test]
    fn frames_at_or_above_the_rate_are_refused() {
        assert_eq!(
            tc("00:00:01:25").to_frame(25),
            Err(TimecodeError::FramesTooHigh { frames: 25, nominal: 25 })
        );
        assert!(tc("00:00:01:24").to_frame(25).is_ok());
        assert!(tc("00:00:01;30").to_frame(30).is_err());
        assert!(tc("00:00:01:100").to_frame(60).is_err());
    }

    #[test]
    fn drop_frame_only_at_its_rates() {
        for nominal in [24, 25, 50] {
            let e = tc("00:00:10;00").to_frame(nominal).unwrap_err();
            assert_eq!(e, TimecodeError::NoDropFrame { nominal });
            assert!(e.to_string().contains("29.97"), "{e}");
        }
    }

    /// SC-002: at 29.97 and 59.94, every frame around every minute boundary over 24 hours
    /// round-trips, and every skipped label is refused.
    #[test]
    fn drop_frame_24h_table() {
        for nominal in [30u32, 60] {
            let d = dropped_per_minute(nominal).unwrap();
            let span = u64::from(d) + 2;
            for minute in 0..24 * 60u32 {
                let (h, m) = ((minute / 60) as u8, (minute % 60) as u8);
                // The first label of this minute that exists.
                let first = if m % 10 == 0 { 0 } else { d as u16 };
                let n = Timecode::from_parts(h, m, 0, first, true).to_frame(nominal).unwrap();
                for k in n.saturating_sub(span)..=n + span {
                    let label = frame_to_timecode(k, nominal, true);
                    assert_eq!(label.to_frame(nominal), Ok(k), "{label} at {nominal}");
                }
                if m % 10 != 0 {
                    for f in 0..d as u16 {
                        let skipped = Timecode::from_parts(h, m, 0, f, true);
                        assert_eq!(
                            skipped.to_frame(nominal),
                            Err(TimecodeError::Skipped { dropped: d }),
                            "{skipped}"
                        );
                    }
                }
            }
            // A day of drop-frame timecode is exactly this many frames.
            let day = u64::from(nominal) * 86_400 - u64::from(d) * 24 * 54;
            assert_eq!(
                frame_to_timecode(day - 1, nominal, true).to_string(),
                format!("23:59:59;{:02}", nominal - 1)
            );
        }
    }

    #[test]
    fn skipped_label_message_names_the_frames() {
        let e = tc("00:01:00;00").to_frame(30).unwrap_err();
        assert!(e.to_string().contains("00 to 01"), "{e}");
    }

    fn tb(rate: (u32, u32), start: Option<&str>) -> TimeBase {
        TimeBase::new(Some(rate), false, Ok(start.map(tc)))
    }

    fn at(base: &TimeBase, text: &str) -> Result<ResolvedTime, ResolveError> {
        base.resolve(&TimeRef::parse(text).unwrap(), None)
    }

    /// T024's cases (data-model.md › TimeBase).
    #[test]
    fn resolves_timecode_and_frames() {
        let r = at(&tb((25, 1), None), "00:00:10:12").unwrap();
        assert_eq!(
            (r.frame, r.at, r.written.as_deref()),
            (Some(262), Ts::from_micros(10_480_000), Some("00:00:10:12"))
        );
        let r = at(&tb((30000, 1001), None), "00:01:00;02").unwrap();
        assert_eq!(r.frame, Some(1800));
        assert_eq!(r.at, Ts::from_micros(60_060_000));
        let r = at(&tb((25, 1), None), "262f").unwrap();
        assert_eq!(
            (r.frame, r.at, r.written.as_deref()),
            (Some(262), Ts::from_micros(10_480_000), Some("262f"))
        );
        let r = at(&tb((25, 1), None), "1:30.5").unwrap();
        assert_eq!((r.frame, r.written), (None, None), "clock times pass through");
    }

    #[test]
    fn the_start_timecode_is_subtracted_from_positions() {
        let base = tb((25, 1), Some("01:00:00:00"));
        assert_eq!(at(&base, "01:00:10:00").unwrap().at, Ts::from_micros(10_000_000));
        let e = at(&base, "00:59:59:24").unwrap_err();
        assert!(e.0.contains("before the video's start timecode 01:00:00:00"), "{e}");
        // Frame numbers don't count from the start timecode.
        assert_eq!(at(&base, "250f").unwrap().at, Ts::from_micros(10_000_000));
        // An override of `none` ignores the tag.
        let none = TimeBase::new(Some((25, 1)), false, Ok(None));
        assert_eq!(at(&none, "00:00:10:00").unwrap().at, Ts::from_micros(10_000_000));
    }

    /// Senior review 006 T064 M1: `:` and `;` labels count differently, so a position in one
    /// isn't counted from a start timecode in the other (it was 4.6 s off per hour).
    #[test]
    fn mixed_drop_and_non_drop_are_refused() {
        let df = tb((30000, 1001), Some("01:00:00;00"));
        let e = at(&df, "01:00:01:00").unwrap_err();
        assert!(e.0.contains("non-drop-frame timecode") && e.0.contains("write it with ';'"), "{e}");
        assert_eq!(at(&df, "01:00:01;00").unwrap().frame, Some(30));
        assert!(!df.before_start(&TimeRef::parse("00:59:00:00").unwrap()));
        let ndf = tb((30000, 1001), Some("01:00:00:00"));
        let e = at(&ndf, "01:00:10;00").unwrap_err();
        assert!(e.0.contains("drop-frame timecode") && e.0.contains("write it with ':'"), "{e}");
        assert_eq!(at(&ndf, "01:00:10:00").unwrap().frame, Some(300));
        // Frame numbers don't involve the start timecode, and neither do lengths.
        assert!(at(&df, "250f").is_ok());
        assert_eq!(df.timecode_frames(&tc("00:00:01:00"), false), Ok(30));
    }

    #[test]
    fn drop_frame_at_25_fps_is_an_error() {
        let e = at(&tb((25, 1), None), "00:00:10;00").unwrap_err();
        assert!(e.0.contains("29.97"), "{e}");
    }

    #[test]
    fn an_invalid_tag_is_an_error_only_when_timecode_is_used() {
        let base = TimeBase::new(Some((25, 1)), false, Err("bad tag".into()));
        assert_eq!(at(&base, "00:00:01:00").unwrap_err().0, "bad tag");
        assert!(at(&base, "25f").is_ok());
        assert!(at(&base, "1.5").is_ok());
        // A DF tag on a rate without DF also fails only when used.
        let base = tb((25, 1), Some("01:00:00;00"));
        assert!(at(&base, "01:00:01:00").unwrap_err().0.contains("start timecode"));
        assert!(at(&base, "25f").is_ok());
    }

    /// Senior review 006 US2 H1: ffprobe's base and average rates, as real files report them.
    #[test]
    fn the_rate_is_chosen_after_snapping() {
        let pick = |b, a| choose_rate(Some(b), Some(a));
        assert_eq!(pick((30, 1), (30000, 1001)), Some((30000, 1001)), "a 29.97 file whose base reads 30");
        assert_eq!(pick((24, 1), (24000, 1001)), Some((24000, 1001)));
        assert_eq!(pick((60, 1), (60000, 1001)), Some((60000, 1001)));
        assert_eq!(pick((30, 1), (2999, 100)), Some((30, 1)), "a 30 fps file with a dropped frame");
        assert_eq!(pick((30000, 1001), (2997, 100)), Some((30000, 1001)));
        assert_eq!(pick((60, 1), (25, 1)), Some((25, 1)), "VFR: the average");
        assert_eq!(choose_rate(None, Some((25, 1))), Some((25, 1)));
        assert_eq!(choose_rate(Some((25, 1)), None), Some((25, 1)));
        assert_eq!(choose_rate(Some((0, 1)), Some((25, 0))), None);
        assert_eq!(TimeBase::new(Some((48000, 1001)), false, Ok(None)).nominal, Some(48));
    }

    #[test]
    fn drop_frame_lengths_are_refused() {
        let base = tb((30000, 1001), None);
        let start = at(&base, "00:00:10;00").unwrap();
        let e = base.resolve_length(&TimeRef::parse("00:01:00;02").unwrap(), &start, None).unwrap_err();
        assert!(e.0.contains("a length counts frames"), "{e}");
        assert!(base.resolve_length(&TimeRef::parse("00:01:00:02").unwrap(), &start, None).is_ok());
    }

    #[test]
    fn rates_within_tolerance_snap_to_the_ntsc_rates() {
        assert_eq!(TimeBase::new(Some((2997, 100)), false, Ok(None)).rate, Some((30000, 1001)));
        assert!(TimeBase::new(Some((2997, 100)), false, Ok(None)).drop_allowed);
        assert_eq!(TimeBase::new(Some((5994, 100)), false, Ok(None)).nominal, Some(60));
        assert_eq!(TimeBase::new(Some((23976, 1000)), false, Ok(None)).rate, Some((24000, 1001)));
        let thirty = TimeBase::new(Some((30, 1)), false, Ok(None));
        assert_eq!((thirty.rate, thirty.drop_allowed), (Some((30, 1)), false));
        assert_eq!(TimeBase::new(Some((25, 1)), false, Ok(None)).nominal, Some(25));
    }

    #[test]
    fn lengths_count_frames_without_the_start_timecode() {
        let base = tb((25, 1), Some("01:00:00:00"));
        let start = at(&base, "01:00:02:00").unwrap();
        let end = base.resolve_length(&TimeRef::parse("00:00:04:00").unwrap(), &start, None).unwrap();
        assert_eq!((end.at, end.frame), (Ts::from_micros(6_000_000), Some(150)));
        let end = base.resolve_length(&TimeRef::Frame(150), &start, None).unwrap();
        assert_eq!(end.at, Ts::from_micros(8_000_000));
        // From a clock-time start at a constant rate: the length is added.
        let start = ResolvedTime { at: Ts::from_micros(1_000_000), frame: None, written: None };
        let end = base.resolve_length(&TimeRef::Frame(25), &start, None).unwrap();
        assert_eq!(end.at, Ts::from_micros(2_000_000));
    }

    #[test]
    fn times_round_down_to_the_microsecond() {
        // Frame 1 at 30000/1001 is 33366.66… µs.
        assert_eq!(at(&tb((30000, 1001), None), "1f").unwrap().at, Ts::from_micros(33_366));
        assert_eq!(at(&tb((24000, 1001), None), "1f").unwrap().at, Ts::from_micros(41_708));
    }

    #[test]
    fn vfr_frames_use_the_real_frame_times() {
        let times = [0, 40_000, 70_000, 130_000].map(Ts::from_micros);
        let base = TimeBase::new(Some((25, 1)), true, Ok(None));
        let r = base.resolve(&TimeRef::Frame(2), Some(&times)).unwrap();
        assert_eq!(r.at, Ts::from_micros(70_000));
        let e = base.resolve(&TimeRef::Frame(9), Some(&times)).unwrap_err();
        assert!(e.0.contains("past the last frame"), "{e}");
        let end = base.resolve_length(&TimeRef::Frame(2), &r, Some(&times)).unwrap_err();
        assert!(end.0.contains("past the last frame"), "{end}");
        let start = ResolvedTime { at: Ts::from_micros(40_000), frame: None, written: None };
        let end = base.resolve_length(&TimeRef::Frame(2), &start, Some(&times)).unwrap();
        assert_eq!((end.at, end.frame), (Ts::from_micros(130_000), Some(3)));
    }

    #[test]
    fn no_video_stream_refuses_frames_and_timecode() {
        let base = TimeBase::new(None, false, Ok(None));
        for text in ["10f", "00:00:01:00"] {
            assert!(at(&base, text).unwrap_err().0.contains("no video stream"), "{text}");
        }
        assert!(at(&base, "10").is_ok());
    }
}
