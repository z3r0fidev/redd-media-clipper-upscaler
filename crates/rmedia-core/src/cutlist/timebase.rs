//! Resolving timecode and frame numbers against one source: frame rate, drop-frame arithmetic,
//! start timecode and variable-frame-rate frame times (research R1–R3).

use crate::time::Timecode;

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
        frames as u16,
        drop && dropped_per_minute(nominal).is_some(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::TimeRef;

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
}
