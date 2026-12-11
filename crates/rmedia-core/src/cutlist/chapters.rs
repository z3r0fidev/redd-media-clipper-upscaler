//! Embedded chapters: selection and expansion into clips (research R6).
//!
//! A chapter becomes an ordinary clip: its times shifted from the container timeline to user
//! time (`- zero_point()`), its title as the clip's name, and its number as `{index}`.

use std::ops::RangeInclusive;

use crate::cutlist::{SkippedEntry, display_safe};
use crate::error::SkipCode;
use crate::probe::Chapter;
use crate::request::Origin;
use crate::time::Ts;

/// Which chapters to cut (`--chapters-select`, `--chapters-title`, a manifest's `chapters`).
/// Both empty means every chapter; otherwise the union of the two.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChapterSelect {
    pub numbers: Vec<RangeInclusive<u32>>,
    /// Exact titles, matched without regard to case.
    pub titles: Vec<String>,
}

impl ChapterSelect {
    /// Every chapter.
    pub fn all() -> Self {
        ChapterSelect::default()
    }

    /// Parses `2,4-6` (1-based chapter numbers and inclusive ranges).
    pub fn parse_numbers(text: &str) -> Result<Vec<RangeInclusive<u32>>, String> {
        let bad = |part: &str, why: &str| format!("chapter selection \"{text}\": \"{part}\" {why}");
        let number = |part: &str, n: &str| -> Result<u32, String> {
            let n = n.trim();
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad(part, "is not a chapter number or a range like 4-6"));
            }
            match n.parse::<u32>() {
                Ok(0) => Err(bad(part, "is not a chapter: chapters are numbered from 1")),
                Ok(v) => Ok(v),
                Err(_) => Err(bad(part, "is too large")),
            }
        };
        if text.trim().is_empty() {
            return Err("chapter selection is empty (expected numbers like 2,4-6)".into());
        }
        text.split(',')
            .map(|part| {
                let (a, b) = match part.split_once('-') {
                    Some((a, b)) => (number(part, a)?, number(part, b)?),
                    None => {
                        let n = number(part, part)?;
                        (n, n)
                    }
                };
                if a > b {
                    return Err(bad(part, "counts backwards (write the smaller number first)"));
                }
                Ok(a..=b)
            })
            .collect()
    }

    pub fn is_all(&self) -> bool {
        self.numbers.is_empty() && self.titles.is_empty()
    }

    /// The numbers as [`ChapterSelect::parse_numbers`] reads them (`2,4-6`); empty for none.
    pub fn numbers_text(&self) -> String {
        self.numbers
            .iter()
            .map(|r| {
                if r.start() == r.end() {
                    r.start().to_string()
                } else {
                    format!("{}-{}", r.start(), r.end())
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn selects(&self, ch: &Chapter) -> bool {
        self.is_all()
            || self.numbers.iter().any(|r| r.contains(&ch.number))
            || ch.title.as_deref().is_some_and(|t| {
                // Any case, Unicode included, against the title as shown.
                let t = display_safe(t).trim().to_lowercase();
                self.titles.iter().any(|s| s.trim().to_lowercase() == t)
            })
    }
}

/// One chapter as a clip, in user time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterClip {
    pub start: Ts,
    pub end: Ts,
    /// The title (made safe to print), or `Chapter 07` when it has none.
    pub name: String,
    /// The chapter number: the clip's `{index}`.
    pub index: usize,
    pub origin: Origin,
}

/// The clips of a video's chapters, and the chapters that give none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Expanded {
    pub clips: Vec<ChapterClip>,
    pub skipped: Vec<SkippedEntry>,
}

/// Expands `chapters` (container timeline) into clips in user time (`- zero`, clamped at 0).
/// A selection that matches no chapter is an error; `chapters` must not be empty (the caller
/// reports `NO_CHAPTERS`).
pub fn expand(chapters: &[Chapter], zero: Ts, select: &ChapterSelect) -> Result<Expanded, String> {
    let mut out = Expanded::default();
    for ch in chapters {
        // The title as shown: JSON and the terminal never get its control characters.
        let title = ch.title.as_deref().map(|t| display_safe(t).into_owned());
        let origin = Origin::Chapter { number: ch.number, title: title.clone() };
        if !select.selects(ch) {
            out.skipped.push(SkippedEntry::new(origin, SkipCode::NotSelected));
            continue;
        }
        let (start, end) = (ch.start.saturating_sub(zero), ch.end.saturating_sub(zero));
        if end <= start {
            out.skipped.push(SkippedEntry::new(origin, SkipCode::EmptyChapter));
            continue;
        }
        // A blank title, or one of only dots (`.`, `..` are not names), gets a numbered name.
        let name = match title.as_deref().map(str::trim).filter(|t| !t.trim_matches(['.', ' ']).is_empty()) {
            Some(t) => t.to_owned(),
            None => format!("Chapter {:02}", ch.number),
        };
        out.clips.push(ChapterClip { start, end, name, index: ch.number as usize, origin });
    }
    let selected_any =
        out.clips.len() + out.skipped.iter().filter(|s| s.code != SkipCode::NotSelected).count();
    if selected_any == 0 {
        let mut wanted: Vec<String> = select
            .numbers
            .iter()
            .map(|r| {
                if r.start() == r.end() {
                    r.start().to_string()
                } else {
                    format!("{}-{}", r.start(), r.end())
                }
            })
            .collect();
        wanted.extend(select.titles.iter().map(|t| format!("\"{t}\"")));
        return Err(format!(
            "the chapter selection {} matches none of the video's {} chapters",
            wanted.join(", "),
            chapters.len()
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(secs: f64) -> Ts {
        Ts::from_secs_f64(secs)
    }

    fn chapters(spec: &[(f64, f64, Option<&str>)]) -> Vec<Chapter> {
        spec.iter()
            .zip(1..)
            .map(|(&(a, b, t), number)| Chapter {
                number,
                start: s(a),
                end: s(b),
                title: t.map(str::to_owned),
            })
            .collect()
    }

    fn five() -> Vec<Chapter> {
        chapters(&[
            (0.0, 2.0, Some("Intro")),
            (2.0, 4.0, Some("Setup")),
            (4.0, 6.0, None),
            (6.0, 8.0, Some("Result \u{1b}[31m!")),
            (8.0, 10.0, Some("Outro")),
        ])
    }

    #[test]
    fn parses_numbers_and_ranges() {
        assert_eq!(ChapterSelect::parse_numbers("2,4-6"), Ok(vec![2..=2, 4..=6]));
        assert_eq!(ChapterSelect::parse_numbers(" 3 , 1-1 "), Ok(vec![3..=3, 1..=1]));
        for (bad, why) in [
            ("0", "numbered from 1"),
            ("4-2", "backwards"),
            ("x", "not a chapter number"),
            ("", "empty"),
            ("2,", "not a chapter number"),
            ("1-", "not a chapter number"),
            ("-3", "not a chapter number"),
            ("99999999999", "too large"),
        ] {
            let e = ChapterSelect::parse_numbers(bad).expect_err(bad);
            assert!(e.contains(why), "{bad:?}: {e}");
        }
    }

    #[test]
    fn every_chapter_by_default_with_titles_numbers_and_origins() {
        let x = expand(&five(), Ts::ZERO, &ChapterSelect::all()).unwrap();
        let got: Vec<_> = x.clips.iter().map(|c| (c.start, c.end, c.name.as_str(), c.index)).collect();
        assert_eq!(
            got,
            [
                (s(0.0), s(2.0), "Intro", 1),
                (s(2.0), s(4.0), "Setup", 2),
                (s(4.0), s(6.0), "Chapter 03", 3),
                (s(6.0), s(8.0), "Result !", 4),
                (s(8.0), s(10.0), "Outro", 5),
            ]
        );
        assert_eq!(x.clips[0].origin, Origin::Chapter { number: 1, title: Some("Intro".into()) });
        assert!(x.skipped.is_empty());
    }

    #[test]
    fn selection_is_the_union_of_numbers_and_titles() {
        let sel = ChapterSelect { numbers: vec![2..=2], titles: vec!["outro".into()] };
        let x = expand(&five(), Ts::ZERO, &sel).unwrap();
        assert_eq!(
            x.clips.iter().map(|c| c.index).collect::<Vec<_>>(),
            [2, 5],
            "{{index}} is the chapter number"
        );
        let skipped: Vec<_> = x.skipped.iter().map(|s| (&s.origin, s.code)).collect();
        assert_eq!(skipped.len(), 3);
        assert!(skipped.iter().all(|(_, c)| *c == SkipCode::NotSelected));
        let sel = ChapterSelect { numbers: vec![4..=9], titles: vec![] };
        assert_eq!(expand(&five(), Ts::ZERO, &sel).unwrap().clips.len(), 2, "ranges past the end are fine");
    }

    #[test]
    fn a_selection_matching_nothing_is_an_error() {
        let sel = ChapterSelect { numbers: vec![7..=9], titles: vec!["Credits".into()] };
        let e = expand(&five(), Ts::ZERO, &sel).unwrap_err();
        assert!(e.contains("7-9") && e.contains("\"Credits\"") && e.contains("5 chapters"), "{e}");
    }

    /// Chapters are on the container timeline; user time 0 is the first video frame (M1).
    #[test]
    fn times_shift_by_the_zero_point_and_clamp_at_zero() {
        let x =
            expand(&chapters(&[(0.0, 3.0, None), (3.0, 6.0, None)]), s(0.52), &ChapterSelect::all()).unwrap();
        let got: Vec<_> = x.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(got, [(s(0.0), s(2.48)), (s(2.48), s(5.48))]);
    }

    #[test]
    fn empty_chapters_are_skipped_with_a_code() {
        let ch = chapters(&[(0.0, 2.0, Some("A")), (2.5, 2.5, Some("Empty")), (3.0, 6.0, Some("B"))]);
        let x = expand(&ch, Ts::ZERO, &ChapterSelect::all()).unwrap();
        assert_eq!(x.clips.iter().map(|c| c.index).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(x.skipped.len(), 1);
        assert_eq!((x.skipped[0].code, &x.skipped[0].message[..]), (SkipCode::EmptyChapter, "has no length"));
        // A chapter that ends before the video starts is empty too.
        let x =
            expand(&chapters(&[(0.0, 0.2, None), (0.2, 4.0, None)]), s(0.5), &ChapterSelect::all()).unwrap();
        assert_eq!((x.clips.len(), x.skipped[0].code), (1, SkipCode::EmptyChapter));
        // Selected chapters that are all empty: not "matches nothing", just nothing to cut.
        let x = expand(&chapters(&[(1.0, 1.0, None)]), Ts::ZERO, &ChapterSelect::all()).unwrap();
        assert!(x.clips.is_empty() && x.skipped.len() == 1);
    }

    #[test]
    fn blank_titles_get_a_numbered_name() {
        let x = expand(
            &chapters(&[(0.0, 1.0, Some("  ")), (1.0, 2.0, Some("\u{1b}[2J"))]),
            Ts::ZERO,
            &ChapterSelect::all(),
        )
        .unwrap();
        assert_eq!(x.clips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Chapter 01", "Chapter 02"]);
        let x = expand(
            &chapters(&[(0.0, 1.0, Some("..")), (1.0, 2.0, Some(" . "))]),
            Ts::ZERO,
            &ChapterSelect::all(),
        )
        .unwrap();
        assert_eq!(x.clips.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Chapter 01", "Chapter 02"]);
    }

    /// The origin carries the title as shown (review 006 M1: JSON gets no escapes either).
    #[test]
    fn origins_carry_the_safe_title() {
        let x = expand(&five(), Ts::ZERO, &ChapterSelect::all()).unwrap();
        assert_eq!(x.clips[3].origin, Origin::Chapter { number: 4, title: Some("Result !".into()) });
    }

    #[test]
    fn titles_match_in_any_case_unicode_included() {
        let ch = chapters(&[(0.0, 1.0, Some("Épilogue")), (1.0, 2.0, Some("x"))]);
        let sel = ChapterSelect { numbers: vec![], titles: vec!["épilogue".into()] };
        assert_eq!(expand(&ch, Ts::ZERO, &sel).unwrap().clips.len(), 1);
    }
}
