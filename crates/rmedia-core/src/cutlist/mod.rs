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
    /// An EDL's source to keep (`--edl-source`, a manifest's `edl_source`; research R4).
    pub edl_source: Option<String>,
}

/// One clip of a cut list, before its times are resolved against a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutEntry {
    pub start: TimeRef,
    pub end: EntryEnd,
    pub name: Option<String>,
    pub origin: Origin,
    pub note: Option<EntryNote>,
    /// An EDL event's source identity: its clip name, file name or reel (research R4).
    pub identity: Option<String>,
    /// An EDL event's `M2` speed in frames per second, as written; checked against the video's
    /// rate when planned (`EDL_SPEED_CHANGE`).
    pub speed: Option<String>,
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

/// Reads a cut-list file of `kind` (`None` = recognise it, [`detect_kind`]) into a source's
/// cuts. A clip list stays explicit clips; other kinds are checked completely now and expanded
/// per source when planned (FR-012). `edl_source` is kept on an EDL (research R4).
pub fn load(
    path: &std::path::Path,
    kind: Option<CutListKind>,
    edl_source: Option<&str>,
) -> Result<crate::request::CutSource, Vec<crate::plan::Issue>> {
    use crate::request::CutSource;
    // The extension decides first; otherwise the first 4 KiB (senior review 006 US3 M5).
    let kind = kind.unwrap_or_else(|| {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("edl")) {
            return CutListKind::Edl;
        }
        let mut head = Vec::new();
        let read = std::fs::File::open(path)
            .and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, 4096), &mut head));
        match read {
            Ok(_) => detect_kind(path, &String::from_utf8_lossy(&head)),
            // An unreadable file is reported by the clip-list reader.
            Err(_) => CutListKind::Clips,
        }
    });
    match kind {
        CutListKind::Clips => crate::input::cliplist::load(path).map(CutSource::Clips),
        CutListKind::Edl => edl::load(path).map(|mut l| {
            l.edl_source = edl_source.map(str::to_owned);
            CutSource::List(l)
        }),
        other => Err(vec![crate::plan::Issue {
            severity: crate::plan::Severity::Error,
            code: crate::error::IssueCode::InvalidInput,
            origin: crate::request::Origin::Cli,
            message: format!("{}: --list-kind {} is not available yet", path.display(), other.as_str()),
            detail: None,
        }]),
    }
}

/// Recognises a cut list's kind for `--list-kind auto` (research R9): an `.edl` extension, or
/// `TITLE:`/`FCM:` as the first non-blank line, is an EDL; anything else is a clip list.
pub fn detect_kind(path: &std::path::Path, text: &str) -> CutListKind {
    let edl_ext = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("edl"));
    let first =
        text.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let head = first.get(..6).unwrap_or(first).to_ascii_uppercase();
    // An EDL without a header starts with an event line: a number, a reel, a channel, a
    // transition and four timecodes.
    let tokens: Vec<&str> = first.split_whitespace().collect();
    let is_tc = |t: &&str| {
        let p: Vec<&str> = t.split([':', ';', '.']).collect();
        p.len() == 4
            && p.iter().all(|x| !x.is_empty() && x.len() <= 3 && x.bytes().all(|b| b.is_ascii_digit()))
    };
    let event_line = tokens.len() >= 8
        && tokens[0].bytes().all(|b| b.is_ascii_digit())
        && tokens[tokens.len() - 4..].iter().all(is_tc);
    if edl_ext || head.starts_with("TITLE:") || head.starts_with("FCM:") || event_line {
        CutListKind::Edl
    } else {
        CutListKind::Clips
    }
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
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}'
    )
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
    fn kinds_are_recognised() {
        use std::path::Path;
        let k = |name: &str, text: &str| detect_kind(Path::new(name), text);
        assert_eq!(k("a.EDL", "1 2"), CutListKind::Edl);
        assert_eq!(k("a.txt", "\u{feff}\n  title: x\n"), CutListKind::Edl);
        assert_eq!(k("a.txt", "FCM: DROP FRAME"), CutListKind::Edl);
        assert_eq!(
            k("a.txt", "001 AX V C 01:00:00:00 01:00:01:00 00:00:00:00 00:00:01:00"),
            CutListKind::Edl
        );
        assert_eq!(k("a.txt", "1:00 2:00 intro"), CutListKind::Clips);
        assert_eq!(k("a.txt", "00:00:01:00 00:00:02:00 a b c d e f"), CutListKind::Clips);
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
