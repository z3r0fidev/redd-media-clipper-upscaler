//! Cut lists (feature 006): new sources of clips. Embedded chapters, YouTube chapter text,
//! CMX3600 EDLs and LosslessCut CSV files are read, checked completely, and turned into the
//! same clips a clip list gives (specs/006-cut-lists/data-model.md).

pub mod chapters;
pub mod edl;
pub mod losslesscut;
pub mod timebase;
pub mod youtube;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::SkipCode;
use crate::request::Origin;
use crate::time::TimeRef;

/// The kind of a cut-list file (FR-011). Embedded chapters aren't a file kind
/// (`CutSource::Chapters`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum CutListKind {
    /// Today's clip list (`start end name` lines).
    #[serde(rename = "clips")]
    Clips,
    #[serde(rename = "youtube")]
    YouTube,
    #[serde(rename = "edl")]
    Edl,
    /// LosslessCut CSV in seconds.
    #[serde(rename = "losslesscut")]
    LosslessCut,
    /// LosslessCut CSV in frames.
    #[serde(rename = "losslesscut-frames")]
    LosslessCutFrames,
}

impl CutListKind {
    pub fn as_str(self) -> &'static str {
        match self {
            CutListKind::Clips => "clips",
            CutListKind::YouTube => "youtube",
            CutListKind::Edl => "edl",
            CutListKind::LosslessCut => "losslesscut",
            CutListKind::LosslessCutFrames => "losslesscut-frames",
        }
    }
}

/// A parsed and checked cut list (data-model.md › CutList). Parsing finishes before anything
/// runs (FR-012); times are resolved against each source when planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutList {
    pub kind: CutListKind,
    pub file: PathBuf,
    /// An EDL's `TITLE:`.
    pub title: Option<String>,
    pub entries: Vec<CutEntry>,
    pub skipped: Vec<SkippedEntry>,
    /// An EDL's frame-code mode, as its first `FCM:` line says.
    pub fcm: Option<Fcm>,
    /// Notes for the dry run (ignored columns, rate mismatches).
    pub notes: Vec<String>,
}

/// One clip of a cut list, before its times are resolved against a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutEntry {
    pub start: TimeRef,
    pub end: EntryEnd,
    pub name: Option<String>,
    pub origin: Origin,
    pub note: Option<EntryNote>,
}

/// How a cut-list entry ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryEnd {
    At(TimeRef),
    Duration(TimeRef),
    /// YouTube: the next entry's start (filled in while parsing; the last becomes `EndOfMedia`).
    NextStart,
    EndOfMedia,
}

/// Something about an entry the dry run shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum EntryNote {
    /// The EDL event is the incoming side of a dissolve (`D`), cut over its full range
    /// (Clarification 3).
    Dissolve { frames: u32 },
    /// The incoming side of a wipe (`W…`).
    Wipe { frames: u32 },
}

/// An entry that gives no clip, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SkippedEntry {
    pub origin: Origin,
    pub code: SkipCode,
    pub message: String,
}

impl SkippedEntry {
    pub fn new(origin: Origin, code: SkipCode) -> Self {
        SkippedEntry { origin, code, message: code.message().to_owned() }
    }
}

/// An EDL's frame-code mode (`FCM: DROP FRAME` / `FCM: NON-DROP FRAME`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum Fcm {
    Drop,
    NonDrop,
}

/// One cut-list source of a plan, for the dry run (contracts/json-output.md › `cut_lists[]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CutListReport {
    #[serde(serialize_with = "crate::pathser::path")]
    pub source: PathBuf,
    /// `chapters`, or the file's kind (`clips`, `youtube`, `edl`, `losslesscut`,
    /// `losslesscut-frames`).
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "crate::pathser::opt_path")]
    #[cfg_attr(feature = "ts", ts(optional, type = "string"))]
    pub file: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fcm: Option<Fcm>,
    /// The start timecode used, as written (`--start-timecode`, then the tag).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub start_timecode: Option<String>,
    /// The rate timecode and frames resolve with, as `num/den`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub frame_rate: Option<String>,
    pub vfr: bool,
    /// Clips planned from this source.
    pub clips: usize,
    pub skipped: Vec<SkippedEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<String>>", optional))]
    pub notes: Vec<String>,
}

/// Text from a file (a chapter title, a clip name) made safe to print: ANSI escape sequences
/// (`ESC [ … final`) and every other control character are removed, so a title can't move the
/// cursor or recolour the terminal.
pub fn display_safe(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(|c| c.is_control() || is_invisible(c)) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                // A CSI sequence runs to its final byte (0x40–0x7E).
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&c) {
                            break;
                        }
                    }
                }
                // OSC, DCS, APC, PM and SOS strings run to BEL or ST (ESC \\), payload and all.
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                // Other escapes are two characters.
                _ => {}
            }
        } else if !c.is_control() && !is_invisible(c) {
            out.push(c);
        }
    }
    std::borrow::Cow::Owned(out)
}

/// Format characters that can make text look like something else: bidi embeddings, overrides
/// and isolates, zero-width characters, the BOM, and line/paragraph separators.
pub fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_safe_removes_escapes_and_controls() {
        let cases = [
            ("Outro", "Outro"),
            ("Émoji \u{1b}[2J🎬", "Émoji 🎬"),
            ("\u{1b}[31;1mred\u{1b}[0m", "red"),
            ("a\u{1b}]8;;http://x\u{7}link\u{1b}]8;;\u{1b}\\", "alink"),
            ("a\u{1b}]unterminated", "a"),
            ("Intro\u{202e}4pm.exe", "Intro4pm.exe"),
            ("zero\u{200b}width\u{feff}", "zerowidth"),
            ("tab\there\r\nbell\u{7}", "tabherebell"),
            ("\u{1b}", ""),
            ("\u{1b}[", ""),
            ("日本語 / slash: \"q\"", "日本語 / slash: \"q\""),
        ];
        for (input, want) in cases {
            assert_eq!(display_safe(input), want, "{input:?}");
        }
        assert!(matches!(display_safe("plain"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn kinds_serialize_as_the_contract_names() {
        for (k, name) in [
            (CutListKind::Clips, "clips"),
            (CutListKind::YouTube, "youtube"),
            (CutListKind::Edl, "edl"),
            (CutListKind::LosslessCut, "losslesscut"),
            (CutListKind::LosslessCutFrames, "losslesscut-frames"),
        ] {
            assert_eq!(serde_json::to_value(k).unwrap(), name);
            assert_eq!(k.as_str(), name);
        }
    }
}
