//! Error type with stable, machine-readable codes (see contracts/json-output.md).

use std::path::PathBuf;

use serde::Serialize;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    InvalidInput(String),
    #[error("source not found: {}", .0.display())]
    SourceMissing(PathBuf),
    #[error("cannot read media {}: {message}", path.display())]
    ProbeFailed { path: PathBuf, message: String },
    #[error("output already exists: {}", .0.display())]
    OutputExists(PathBuf),
    #[error("cannot write output {}: {message}", path.display())]
    OutputUnwritable { path: PathBuf, message: String },
    #[error("not enough disk space writing {}", .0.display())]
    DiskFull(PathBuf),
    /// An external tool failed. `tool` names it ("ffmpeg" unless said otherwise, see
    /// [`Error::engine_failed`]); the JSON code is `ENGINE_FAILED` for every tool.
    #[error("{tool} failed: {message}")]
    EngineFailed { tool: String, message: String, stderr_tail: String },
    #[error("output verification failed: {0}")]
    VerifyFailed(String),
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    EngineMissing(String),
    /// A size budget cannot be met (feature 003). At plan time only `min_bytes` is set (the
    /// static floor); after the search's floor sample, `fits_secs` (the longest range that fits)
    /// and `best_bytes` (the smallest size reached).
    #[error("{}", budget_message(*fits_secs, *best_bytes, *min_bytes))]
    BudgetUnreachable { fits_secs: Option<f64>, best_bytes: Option<u64>, min_bytes: Option<u64> },
    /// A smart job that may not fall back (strict mode) could not be smart-cut (feature 004).
    #[error("smart cut not possible: {}", .0.message())]
    SmartUnavailable(crate::smart::FallbackReason),
    /// A fit job's output stayed over its cap after the last retry (feature 005).
    #[error("{}", fit_failed_message(*cap, attempts))]
    FitFailed { cap: u64, attempts: Vec<crate::fit::FitAttempt> },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Stable, machine-readable problem codes (contracts/json-output.md). They serialise as the
/// SCREAMING_SNAKE_CASE strings that 001 already emitted, plus the 002 additions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum IssueCode {
    InvalidInput,
    SourceMissing,
    ProbeFailed,
    OutputExists,
    OutputUnwritable,
    DiskFull,
    EngineFailed,
    VerifyFailed,
    Cancelled,
    EngineMissing,
    IoError,
    /// A forced quality tier this machine cannot run (002).
    TierUnavailable,
    /// An unknown device preset id (002).
    PresetUnknown,
    /// `hdr=keep` with a preset that cannot carry HDR (002).
    HdrUnsupported,
    /// Warning: a predicted output exceeds a preset's platform limit (002).
    LimitExceeded,
    /// An unknown GIF target id (003).
    TargetUnknown,
    /// A GIF size budget cannot be reached at the target's floors (003).
    BudgetUnreachable,
    /// Warning: the result is over the soft budget and within the hard one (003).
    OverRecommended,
    /// Warning: an optional GIF engine that mattered is unavailable; another one was used (003).
    EngineFallback,
    /// Notice: the frame rate is not exact in GIF's centisecond delays (003).
    TimingApproximate,
    /// Warning: the range is longer than the GIF target's recommended duration (003).
    LongRange,
    /// Warning: a smart job is cut in accurate mode instead; `detail.reason` says why (004).
    SmartFallback,
    /// A smart job that may not fall back (strict mode) cannot be smart-cut (004).
    SmartUnavailable,
    /// Notice: the job also upscales or makes a GIF, so smart cut does not apply (004).
    SmartNotApplied,
    /// The range is longer than the video target allows, and trimming is not allowed (005).
    RangeTooLong,
    /// Notice: a fit lowered the output size or the audio bitrate to meet its cap (005).
    FitLowered,
    /// Notice: a fit shortened the range (length limit or budget; trimming allowed) (005).
    FitTrimmed,
    /// A fit job stayed over its cap after the last retry (005).
    FitFailed,
    /// Chapters were asked for and the video has none (006). A warning per source; an error
    /// (exit 5) when nothing was planned (research R6).
    NoChapters,
}

/// Why an entry of a cut list (or a chapter) gives no clip (feature 006, data-model.md ›
/// SkipCode). Stable `SCREAMING_SNAKE_CASE` strings in JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum SkipCode {
    /// A chapter or entry with no length after resolving.
    EmptyChapter,
    /// A chapter left out by `--chapters-select`/`--chapters-title`.
    NotSelected,
    /// An EDL event on audio tracks only.
    EdlAudioOnly,
    /// The zero-length outgoing line of a dissolve or wipe.
    EdlTransitionOutgoing,
    /// Any other EDL event whose source in equals its source out.
    EdlZeroLength,
    /// A key event (`K`, `KB`, `KO`).
    EdlKey,
    /// An event with an `M2` retime.
    EdlSpeedChange,
    /// Black or bars (`BL`, `BLACK`, `BARS`).
    EdlGenerator,
    /// An event whose clip or reel isn't this video's.
    EdlOtherSource,
}

impl SkipCode {
    pub fn as_str(self) -> &'static str {
        match self {
            SkipCode::EmptyChapter => "EMPTY_CHAPTER",
            SkipCode::NotSelected => "NOT_SELECTED",
            SkipCode::EdlAudioOnly => "EDL_AUDIO_ONLY",
            SkipCode::EdlTransitionOutgoing => "EDL_TRANSITION_OUTGOING",
            SkipCode::EdlZeroLength => "EDL_ZERO_LENGTH",
            SkipCode::EdlKey => "EDL_KEY",
            SkipCode::EdlSpeedChange => "EDL_SPEED_CHANGE",
            SkipCode::EdlGenerator => "EDL_GENERATOR",
            SkipCode::EdlOtherSource => "EDL_OTHER_SOURCE",
        }
    }

    /// The default message shown with the code.
    pub fn message(self) -> &'static str {
        match self {
            SkipCode::EmptyChapter => "has no length",
            SkipCode::NotSelected => "not selected",
            SkipCode::EdlAudioOnly => "audio only",
            SkipCode::EdlTransitionOutgoing => "the outgoing side of a dissolve or wipe has no length",
            SkipCode::EdlZeroLength => "has no length",
            SkipCode::EdlKey => "a key (superimposition), not a cut",
            SkipCode::EdlSpeedChange => "a speed change (M2), which rmedia doesn't apply",
            SkipCode::EdlGenerator => "black or bars, not footage",
            SkipCode::EdlOtherSource => "from another source",
        }
    }
}

impl std::fmt::Display for SkipCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl IssueCode {
    pub fn as_str(self) -> &'static str {
        match self {
            IssueCode::InvalidInput => "INVALID_INPUT",
            IssueCode::SourceMissing => "SOURCE_MISSING",
            IssueCode::ProbeFailed => "PROBE_FAILED",
            IssueCode::OutputExists => "OUTPUT_EXISTS",
            IssueCode::OutputUnwritable => "OUTPUT_UNWRITABLE",
            IssueCode::DiskFull => "DISK_FULL",
            IssueCode::EngineFailed => "ENGINE_FAILED",
            IssueCode::VerifyFailed => "VERIFY_FAILED",
            IssueCode::Cancelled => "CANCELLED",
            IssueCode::EngineMissing => "ENGINE_MISSING",
            IssueCode::IoError => "IO_ERROR",
            IssueCode::TierUnavailable => "TIER_UNAVAILABLE",
            IssueCode::PresetUnknown => "PRESET_UNKNOWN",
            IssueCode::HdrUnsupported => "HDR_UNSUPPORTED",
            IssueCode::LimitExceeded => "LIMIT_EXCEEDED",
            IssueCode::TargetUnknown => "TARGET_UNKNOWN",
            IssueCode::BudgetUnreachable => "BUDGET_UNREACHABLE",
            IssueCode::OverRecommended => "OVER_RECOMMENDED",
            IssueCode::EngineFallback => "ENGINE_FALLBACK",
            IssueCode::TimingApproximate => "TIMING_APPROXIMATE",
            IssueCode::LongRange => "LONG_RANGE",
            IssueCode::SmartFallback => "SMART_FALLBACK",
            IssueCode::SmartUnavailable => "SMART_UNAVAILABLE",
            IssueCode::SmartNotApplied => "SMART_NOT_APPLIED",
            IssueCode::RangeTooLong => "RANGE_TOO_LONG",
            IssueCode::FitLowered => "FIT_LOWERED",
            IssueCode::FitTrimmed => "FIT_TRIMMED",
            IssueCode::FitFailed => "FIT_FAILED",
            IssueCode::NoChapters => "NO_CHAPTERS",
        }
    }
}

impl std::fmt::Display for IssueCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<&str> for IssueCode {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl Error {
    /// The typed code for this error.
    pub fn issue_code(&self) -> IssueCode {
        match self {
            Error::InvalidInput(_) => IssueCode::InvalidInput,
            Error::SourceMissing(_) => IssueCode::SourceMissing,
            Error::ProbeFailed { .. } => IssueCode::ProbeFailed,
            Error::OutputExists(_) => IssueCode::OutputExists,
            Error::OutputUnwritable { .. } => IssueCode::OutputUnwritable,
            Error::DiskFull(_) => IssueCode::DiskFull,
            Error::EngineFailed { .. } => IssueCode::EngineFailed,
            Error::VerifyFailed(_) => IssueCode::VerifyFailed,
            Error::Cancelled => IssueCode::Cancelled,
            Error::EngineMissing(_) => IssueCode::EngineMissing,
            Error::BudgetUnreachable { .. } => IssueCode::BudgetUnreachable,
            Error::SmartUnavailable(_) => IssueCode::SmartUnavailable,
            Error::FitFailed { .. } => IssueCode::FitFailed,
            Error::Io(_) => IssueCode::IoError,
        }
    }

    /// An ffmpeg failure (the tool most errors come from).
    pub fn engine_failed(message: impl Into<String>, stderr_tail: impl Into<String>) -> Error {
        Error::EngineFailed {
            tool: "ffmpeg".into(),
            message: message.into(),
            stderr_tail: stderr_tail.into(),
        }
    }

    /// Stable code used in JSON output and by the GUI.
    pub fn code(&self) -> &'static str {
        self.issue_code().as_str()
    }

    pub fn info(&self) -> ErrorInfo {
        ErrorInfo {
            code: self.code().to_owned(),
            message: self.to_string(),
            stderr_tail: match self {
                Error::EngineFailed { stderr_tail, .. } if !stderr_tail.is_empty() => {
                    Some(stderr_tail.clone())
                }
                _ => None,
            },
            detail: match self {
                Error::BudgetUnreachable { fits_secs, best_bytes, min_bytes } => Some(ErrorDetail {
                    fits_secs: fits_secs.map(|s| (s * 10.0).round() / 10.0),
                    best_bytes: *best_bytes,
                    min_bytes: *min_bytes,
                    ..ErrorDetail::default()
                }),
                Error::SmartUnavailable(reason) => {
                    Some(ErrorDetail { reason: Some(*reason), ..ErrorDetail::default() })
                }
                Error::FitFailed { cap, attempts } => Some(ErrorDetail {
                    cap: Some(*cap),
                    attempts: Some(attempts.clone()),
                    ..ErrorDetail::default()
                }),
                _ => None,
            },
        }
    }
}

fn fit_failed_message(cap: u64, attempts: &[crate::fit::FitAttempt]) -> String {
    let human = crate::upscale::estimate::human_bytes;
    let last = attempts.last().map_or(0, |a| a.bytes);
    format!(
        "the output is still over its {} cap after {} encodes (last {})",
        human(cap),
        attempts.len(),
        human(last)
    )
}

fn budget_message(fits_secs: Option<f64>, best_bytes: Option<u64>, min_bytes: Option<u64>) -> String {
    let human = crate::upscale::estimate::human_bytes;
    match (fits_secs, best_bytes, min_bytes) {
        (_, _, Some(min)) => format!("the size budget is below the smallest possible GIF ({})", human(min)),
        (Some(s), Some(best), _) => format!(
            "the size budget cannot be reached at the target's lowest settings (smallest {}); about {s:.1} s fits (use --allow-trim to trim)",
            human(best)
        ),
        (Some(s), None, _) => {
            format!("the size budget cannot be reached; about {s:.1} s fits (use --allow-trim to trim)")
        }
        (None, Some(best), _) => {
            format!(
                "the size budget cannot be reached at the target's lowest settings (smallest {})",
                human(best)
            )
        }
        (None, None, None) => "the size budget cannot be reached".into(),
    }
}

/// Serializable error summary for events and reports.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ErrorInfo {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub stderr_tail: Option<String>,
    /// Structured facts about the error (only `BUDGET_UNREACHABLE` has any, feature 003).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub detail: Option<ErrorDetail>,
}

/// `ErrorInfo.detail` (contracts/json-output.md › Outcome): absent fields are not serialised.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ErrorDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fits_secs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub best_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub min_bytes: Option<u64>,
    /// Why a smart job could not be smart-cut (`SMART_UNAVAILABLE`, feature 004).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<crate::smart::FallbackReason>,
    /// A fit's size cap in bytes (`FIT_FAILED`, feature 005).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cap: Option<u64>,
    /// A fit's encodes, in order (`FIT_FAILED`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub attempts: Option<Vec<crate::fit::FitAttempt>>,
    /// The smallest cap that fits the range at the target's floor (`BUDGET_UNREACHABLE` for a
    /// fit).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub min_cap: Option<u64>,
    /// The range's length and the target's limit, in seconds (`RANGE_TOO_LONG`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub len: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max_length: Option<f64>,
    /// A trimmed range's length before and after, in seconds (`FIT_TRIMMED`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub from: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub to: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::IssueCode;

    #[test]
    fn issue_codes_serialize_as_their_names() {
        for code in [
            IssueCode::LongRange,
            IssueCode::SmartFallback,
            IssueCode::SmartUnavailable,
            IssueCode::SmartNotApplied,
        ] {
            assert_eq!(serde_json::to_value(code).unwrap(), code.as_str());
        }
        assert_eq!(IssueCode::SmartNotApplied.as_str(), "SMART_NOT_APPLIED");
    }

    /// Feature 005's codes (contracts/json-output.md).
    #[test]
    fn fit_codes_serialize_as_their_names() {
        for (code, name) in [
            (IssueCode::RangeTooLong, "RANGE_TOO_LONG"),
            (IssueCode::FitLowered, "FIT_LOWERED"),
            (IssueCode::FitTrimmed, "FIT_TRIMMED"),
            (IssueCode::FitFailed, "FIT_FAILED"),
        ] {
            assert_eq!(code.as_str(), name);
            assert_eq!(serde_json::to_value(code).unwrap(), name);
        }
    }

    /// Feature 006's codes (data-model.md › SkipCode; contracts/json-output.md).
    #[test]
    fn cut_list_codes_serialize_as_their_names() {
        use super::SkipCode;
        assert_eq!(IssueCode::NoChapters.as_str(), "NO_CHAPTERS");
        assert_eq!(serde_json::to_value(IssueCode::NoChapters).unwrap(), "NO_CHAPTERS");
        for (code, name) in [
            (SkipCode::EmptyChapter, "EMPTY_CHAPTER"),
            (SkipCode::NotSelected, "NOT_SELECTED"),
            (SkipCode::EdlAudioOnly, "EDL_AUDIO_ONLY"),
            (SkipCode::EdlTransitionOutgoing, "EDL_TRANSITION_OUTGOING"),
            (SkipCode::EdlZeroLength, "EDL_ZERO_LENGTH"),
            (SkipCode::EdlKey, "EDL_KEY"),
            (SkipCode::EdlSpeedChange, "EDL_SPEED_CHANGE"),
            (SkipCode::EdlGenerator, "EDL_GENERATOR"),
            (SkipCode::EdlOtherSource, "EDL_OTHER_SOURCE"),
        ] {
            assert_eq!(code.as_str(), name);
            assert_eq!(serde_json::to_value(code).unwrap(), name);
            assert!(!code.message().is_empty());
        }
    }

    #[test]
    fn a_fit_failure_names_the_cap_and_every_attempt() {
        use crate::fit::FitAttempt;
        let e = super::Error::FitFailed {
            cap: 20_000_000,
            attempts: vec![
                FitAttempt { video_kbps: 3000, bytes: 20_400_000 },
                FitAttempt { video_kbps: 2900, bytes: 20_100_000 },
            ],
        };
        assert_eq!(e.code(), "FIT_FAILED");
        assert_eq!(e.to_string(), "the output is still over its 20.0 MB cap after 2 encodes (last 20.1 MB)");
        let d = e.info().detail.unwrap();
        assert_eq!((d.cap, d.attempts.map(|a| a.len())), (Some(20_000_000), Some(2)));
    }
}
