//! Cut lists (feature 006): new sources of clips. Embedded chapters, YouTube chapter text,
//! CMX3600 EDLs and LosslessCut CSV files are read, checked completely, and turned into the
//! same clips a clip list gives (specs/006-cut-lists/data-model.md).

pub mod chapters;
pub mod edl;
pub mod losslesscut;
pub mod timebase;
pub mod youtube;

use serde::{Deserialize, Serialize};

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

/// Text from a file (a chapter title, a clip name) made safe to print: ANSI escape sequences
/// (`ESC [ … final`) and every other control character are removed, so a title can't move the
/// cursor or recolour the terminal.
pub fn display_safe(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(char::is_control) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // A CSI sequence runs to its final byte (0x40–0x7E); other escapes are two chars.
            if chars.next_if_eq(&'[').is_some() {
                for c in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else if !c.is_control() {
            out.push(c);
        }
    }
    std::borrow::Cow::Owned(out)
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
            ("a\u{1b}]b", "ab"),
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
