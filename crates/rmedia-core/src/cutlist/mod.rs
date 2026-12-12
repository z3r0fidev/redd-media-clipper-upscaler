//! Cut lists (feature 006): new sources of clips. Embedded chapters, YouTube chapter text,
//! CMX3600 EDLs and LosslessCut CSV files are read, checked completely, and turned into the
//! same clips a clip list gives (specs/006-cut-lists/data-model.md).

pub mod chapters;
pub mod edl;
pub mod expand;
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
    /// Warnings with their lines (YouTube's own rules, research R7): shown, and still cut.
    pub warnings: Vec<(Origin, String)>,
    /// An EDL's source to keep (`--edl-source`, a manifest's `edl_source`; research R4).
    pub edl_source: Option<String>,
}

/// The most entries a cut-list file may hold: each becomes a job per input (security review
/// 006 US3 M2).
pub const MAX_ENTRIES: usize = 50_000;

/// The most problems a file reports before reading stops: a hostile 16 MiB file with an
/// error on every line would otherwise hold millions of issues (security review 006 US4 M1).
pub const MAX_ISSUES: usize = 100;

/// Whether `issues` is full; if so, adds the note that reading stopped. Called before each line.
pub(crate) fn issues_full(issues: &mut Vec<crate::plan::Issue>, path: &std::path::Path) -> bool {
    if issues.len() < MAX_ISSUES {
        return false;
    }
    issues.push(line_issue(path, 0, format!("more than {MAX_ISSUES} problems; reading stopped there")));
    true
}

/// A clip name from a list: empty is none; one of only dots (`.`, `..`) would make a `{name}`
/// template invalid, so it becomes `clip`, as in EDLs (security review 006 US4 L4).
pub(crate) fn entry_name(name: &str) -> Option<String> {
    // Control, bidi and invisible characters removed, as for EDL names (security review 006
    // T064 L4): YouTube and LosslessCut names reach the queue, its labels and CSV exports.
    // Line breaks and tabs (a quoted multi-line CSV cell) become spaces first.
    let spaced: String =
        name.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect();
    let name = display_safe(&spaced);
    if name.trim().is_empty() {
        None
    } else if name.trim().trim_matches('.').is_empty() {
        Some("clip".into())
    } else {
        Some(name.into_owned())
    }
}

/// An error for line `line` of `path` (0: the file as a whole).
pub(crate) fn line_issue(path: &std::path::Path, line: usize, message: String) -> crate::plan::Issue {
    crate::plan::Issue {
        severity: crate::plan::Severity::Error,
        code: crate::error::IssueCode::InvalidInput,
        origin: if line == 0 { Origin::Cli } else { Origin::Line { file: path.to_path_buf(), line } },
        message: if line == 0 { format!("{}: {message}", path.display()) } else { message },
        detail: None,
    }
}

/// Reads a cut-list file as text: at most 16 MiB (`MAX_INPUT_BYTES`), UTF-8 only; text that
/// isn't is refused with the line of its first bad byte (SC-004).
pub(crate) fn read_text(path: &std::path::Path, what: &str) -> Result<String, Vec<crate::plan::Issue>> {
    let bytes = crate::input::read_capped(path)
        .map_err(|e| vec![line_issue(path, 0, format!("cannot read {what}: {e}"))])?;
    String::from_utf8(bytes).map_err(|e| {
        let line = crate::input::cliplist::utf8_error_line(e.as_bytes(), &e);
        vec![line_issue(path, line, format!("{what} is not UTF-8 text"))]
    })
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
        CutListKind::YouTube => youtube::load(path).map(CutSource::List),
        CutListKind::LosslessCut => losslesscut::load(path, false).map(CutSource::List),
        CutListKind::LosslessCutFrames => losslesscut::load(path, true).map(CutSource::List),
    }
}

/// Recognises a cut list's kind for `--list-kind auto` (research R9): an `.edl` extension,
/// `TITLE:`/`FCM:` or an event line as the first non-blank line, is an EDL; LosslessCut's header
/// as the first line is `losslesscut`; anything else (YouTube text included, FR-011) is a clip
/// list.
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
    // LosslessCut's header as the first non-blank line, quoted or not (senior review US4 L3).
    let llc_header =
        text.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty()).is_some_and(|l| {
            let cells: Vec<&str> = l.split(',').map(|c| c.trim_matches('"')).collect();
            losslesscut::is_header(&cells)
        });
    if edl_ext || head.starts_with("TITLE:") || head.starts_with("FCM:") || event_line {
        CutListKind::Edl
    } else if llc_header {
        CutListKind::LosslessCut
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

    /// Security review 006 T064 L4: list names lose control, bidi and invisible characters.
    #[test]
    fn entry_names_are_display_safe() {
        assert_eq!(entry_name("a\u{202E}gpj.exe").as_deref(), Some("agpj.exe"));
        assert_eq!(entry_name("two\nlines\u{1b}[2J").as_deref(), Some("two lines"));
        assert_eq!(entry_name("\u{200B}..\u{200B}").as_deref(), Some("clip"));
        assert_eq!(entry_name("\u{1b}").as_deref(), None);
    }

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
        // T045.
        assert_eq!(k("a.csv", "Start,End,Name\n1,2,a\n"), CutListKind::LosslessCut);
        assert_eq!(k("a.txt", "\u{feff}Start,End,Name,tag\r\n"), CutListKind::LosslessCut);
        assert_eq!(k("a.csv", "Start\n1\n"), CutListKind::LosslessCut);
        assert_eq!(k("a.csv", "1,2,a\n"), CutListKind::Clips);
        assert_eq!(k("a.csv", "start,end,name\n"), CutListKind::Clips);
        assert_eq!(k("yt.txt", "0:00 Intro\n1:30 Setup\n12:05 Result\n"), CutListKind::Clips);
        assert_eq!(k("a.txt", ""), CutListKind::Clips);
        assert_eq!(k("a.csv", "\n\"Start\",\"End\",\"Name\"\n"), CutListKind::LosslessCut);
    }

    /// SC-004 for every file kind: not UTF-8 is refused with its line; over 16 MiB is refused.
    #[test]
    fn files_that_are_not_utf8_or_too_big_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("list.txt");
        for kind in
            [CutListKind::YouTube, CutListKind::Edl, CutListKind::LosslessCut, CutListKind::LosslessCutFrames]
        {
            std::fs::write(&f, b"0:00 a\n0:10 b\n0:20 \xff\n").unwrap();
            let e = load(&f, Some(kind), None).unwrap_err();
            assert!(e[0].message.contains("not UTF-8"), "{kind:?}: {e:?}");
            assert_eq!(e[0].origin, Origin::Line { file: f.clone(), line: 3 }, "{kind:?}");
            std::fs::write(&f, vec![b' '; (crate::input::MAX_INPUT_BYTES + 1) as usize]).unwrap();
            let e = load(&f, Some(kind), None).unwrap_err();
            assert!(e[0].message.contains("16 MiB"), "{kind:?}: {e:?}");
        }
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
