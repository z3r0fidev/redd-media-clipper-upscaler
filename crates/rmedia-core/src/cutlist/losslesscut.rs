//! LosslessCut CSV segment lists (FR-010, research R8, contracts/cut-list-formats.md):
//! `start,end,name[,tags…]`, RFC 4180 quoting, the header skipped by LosslessCut's own rule.
//! `losslesscut` takes times (seconds or `HH:MM:SS.mmm`); `losslesscut-frames` takes 0-based
//! frame numbers, which can't be told apart from seconds, so that kind is never guessed.
//!
//! The reader is strict RFC 4180, written here rather than with the `csv` crate: that crate
//! keeps a stray `"` inside an unquoted field, and such a row must be refused with its line
//! (SC-004; progress.md, US4).

use std::path::Path;

use super::{
    CutEntry, CutList, CutListKind, EntryEnd, MAX_ENTRIES, MAX_ISSUES, display_safe, entry_name, issues_full,
    line_issue, read_text,
};

/// LosslessCut writes three columns and its tags; more than this is not a segment list.
const MAX_COLUMNS: usize = 1000;
use crate::plan::Issue;
use crate::request::Origin;
use crate::time::TimeRef;

/// Reads a LosslessCut CSV: at most 16 MiB of UTF-8 (a BOM is dropped).
pub fn load(path: &Path, frames: bool) -> Result<CutList, Vec<Issue>> {
    parse(path, &read_text(path, "the CSV")?, frames)
}

/// Whether a row is LosslessCut's header: exactly `Start`, `Start,End` or `Start,End,Name`,
/// then any tag columns.
pub fn is_header<S: AsRef<str>>(cells: &[S]) -> bool {
    let want = ["Start", "End", "Name"];
    !cells.is_empty() && cells.iter().zip(want).all(|(c, w)| c.as_ref() == w)
}

/// Parses CSV text. Every bad row is reported in one pass (FR-012).
pub fn parse(path: &Path, text: &str, frames: bool) -> Result<CutList, Vec<Issue>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (rows, mut issues) = records(path, text);
    let issue = |line: usize, msg: String| line_issue(path, line, msg);
    let list_kind = if frames { CutListKind::LosslessCutFrames } else { CutListKind::LosslessCut };
    // Blank lines before the header don't hide it (senior review 006 US4 L3).
    let blank = |cells: &[String]| cells.len() == 1 && cells[0].trim().is_empty();
    let mut rows = rows.into_iter().skip_while(|(_, c)| blank(c)).peekable();
    let header = rows.next_if(|(_, cells)| is_header(cells));
    let mut tags = header.as_ref().is_some_and(|(_, c)| c.len() > 3);
    let mut entries = Vec::new();
    for (n, cells) in rows {
        if issues_full(&mut issues, path) {
            break;
        }
        // A blank line is one empty cell.
        if cells.len() == 1 && cells[0].trim().is_empty() {
            continue;
        }
        tags |= cells.len() > 3;
        let time = |cell: &str, what: &str| -> Result<TimeRef, String> {
            let c = cell.trim();
            let bad = || {
                format!("{what} {:?} is not a {}", excerpt(c), if frames { "frame number" } else { "time" })
            };
            if frames {
                if c.is_empty() || !c.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(bad());
                }
                // The parser's message would echo a cell of any length (security review L3).
                return TimeRef::parse(&format!("{c}f"))
                    .map_err(|_| format!("{what} {} is too large a frame number", excerpt(c)));
            }
            // rmedia's time grammar covers both exports (`114.612`, `00:01:54.612`); timecode
            // and frame numbers don't belong in this kind.
            match TimeRef::parse(c) {
                Ok(t @ TimeRef::Clock(_)) => Ok(t),
                _ => Err(bad()),
            }
        };
        let start = time(&cells[0], "start");
        let end = match cells.get(1).map(|c| c.trim()) {
            None | Some("" | "undefined") => Ok(None),
            Some(c) => time(c, "end").map(Some),
        };
        let (start, end) = match (start, end) {
            (Ok(s), Ok(e)) => (s, e),
            (s, e) => {
                for msg in [s.err(), e.err()].into_iter().flatten() {
                    issues.push(issue(n, msg));
                }
                continue;
            }
        };
        if let Some(e) = &end
            && !after(e, &start)
        {
            issues.push(issue(
                n,
                format!(
                    "the end {} is not after the start {}",
                    excerpt(cells[1].trim()),
                    excerpt(cells[0].trim())
                ),
            ));
            continue;
        }
        if entries.len() == MAX_ENTRIES {
            issues.push(issue(n, format!("more than {MAX_ENTRIES} segments")));
            break;
        }
        let name = cells.get(2).and_then(|c| entry_name(c));
        entries.push(CutEntry {
            start,
            end: end.map_or(EntryEnd::EndOfMedia, EntryEnd::At),
            name,
            // Entries name their list kind (contracts/json-output.md › `list_line`).
            origin: Origin::ListLine { file: path.to_path_buf(), line: n, list_kind },
            note: None,
            identity: None,
            speed: None,
        });
    }
    if issues.is_empty() && entries.is_empty() {
        let msg =
            if header.is_some() { "the CSV has a header but no segments" } else { "the CSV has no segments" };
        issues.push(issue(0, msg.into()));
    }
    if !issues.is_empty() {
        // Line order; the file-wide notes (reading stopped) last.
        issues.sort_by_key(|i| match i.origin {
            Origin::Line { line, .. } => line,
            _ => usize::MAX,
        });
        return Err(issues);
    }
    Ok(CutList {
        kind: if frames { CutListKind::LosslessCutFrames } else { CutListKind::LosslessCut },
        file: path.to_path_buf(),
        title: None,
        entries,
        skipped: Vec::new(),
        fcm: None,
        notes: if tags { vec!["the CSV's tag columns (after Name) were ignored".into()] } else { Vec::new() },
        warnings: Vec::new(),
        edl_source: None,
    })
}

fn after(end: &TimeRef, start: &TimeRef) -> bool {
    match (end, start) {
        (TimeRef::Clock(e), TimeRef::Clock(s)) => e > s,
        (TimeRef::Frame(e), TimeRef::Frame(s)) => e > s,
        _ => true,
    }
}

fn excerpt(s: &str) -> String {
    display_safe(&s.chars().take(24).collect::<String>()).into_owned()
}

/// Splits RFC 4180 text into records with the line each starts on. A malformed record is an
/// issue for its line, and reading goes on at the next line; an unclosed quote ends the file.
fn records(path: &Path, text: &str) -> (Vec<(usize, Vec<String>)>, Vec<Issue>) {
    let mut out = Vec::new();
    let mut issues = Vec::new();
    let mut chars = text.chars().peekable();
    let mut line = 1;
    while chars.peek().is_some() {
        // Rows past the entry cap, or past the issue cap, are never needed (security review
        // 006 US4 M1, M2).
        if out.len() > MAX_ENTRIES + 1 || issues.len() >= MAX_ISSUES {
            break;
        }
        let start = line;
        let mut cells = Vec::new();
        let mut cell = String::new();
        let mut error: Option<String> = None;
        loop {
            // One field.
            if chars.next_if_eq(&'"').is_some() {
                let mut closed = false;
                while let Some(c) = chars.next() {
                    match c {
                        '"' if chars.next_if_eq(&'"').is_some() => cell.push('"'),
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\n' => {
                            line += 1;
                            cell.push('\n');
                        }
                        c => cell.push(c),
                    }
                }
                if !closed {
                    issues.push(line_issue(path, start, "a quoted field is never closed".into()));
                    return (out, issues);
                }
                if !matches!(chars.peek(), None | Some(',' | '\n' | '\r')) {
                    error =
                        Some("text after a closing quote (a quote inside a field is written \"\")".into());
                }
            } else {
                while let Some(&c) = chars.peek() {
                    if matches!(c, ',' | '\n' | '\r') {
                        break;
                    }
                    if c == '"' {
                        error = Some("a quote in an unquoted field (quote the field and write \"\")".into());
                    }
                    cell.push(c);
                    chars.next();
                }
            }
            if error.is_some() {
                // Skip to the end of the line and report the record.
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
                line += 1;
                break;
            }
            cells.push(std::mem::take(&mut cell));
            match chars.next() {
                Some(',') if cells.len() >= MAX_COLUMNS => {
                    error = Some(format!("more than {MAX_COLUMNS} columns"));
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                Some(',') => continue,
                Some('\r') if chars.next_if_eq(&'\n').is_some() => {}
                Some('\r') => {
                    // Old Mac line ends: one error for the file, not one per row (senior review
                    // 006 US4 L5).
                    issues.push(line_issue(
                        path,
                        start,
                        "lines end with a carriage return alone; save the CSV with LF or CRLF line ends"
                            .into(),
                    ));
                    return (out, issues);
                }
                _ => {}
            }
            line += 1;
            break;
        }
        match error {
            Some(msg) => issues.push(line_issue(path, start, msg)),
            // Blank lines are dropped here, so a file of them holds no rows.
            None if cells.len() == 1 && cells[0].trim().is_empty() => {}
            None => out.push((start, cells)),
        }
    }
    (out, issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Ts;

    fn p(text: &str) -> CutList {
        parse(Path::new("/w/llc.csv"), text, false).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn errs(text: &str, frames: bool) -> Vec<(usize, String)> {
        parse(Path::new("/w/llc.csv"), text, frames)
            .expect_err("refused")
            .into_iter()
            .map(|i| match i.origin {
                Origin::Line { line, .. } => (line, i.message),
                _ => (0, i.message),
            })
            .collect()
    }

    fn ms(v: i64) -> TimeRef {
        TimeRef::Clock(Ts::from_micros(v * 1000))
    }

    #[test]
    fn header_variants_and_rows_without_one() {
        for text in [
            "Start\n1,2\n",
            "Start,End\n1,2\n",
            "Start,End,Name\n1,2\n",
            "Start,End,Name,tag1,tag2\n1,2\n",
            "1,2\n",
        ] {
            let l = p(text);
            assert_eq!(l.entries.len(), 1, "{text}");
            assert_eq!(l.entries[0].start, ms(1000), "{text}");
        }
        assert_eq!(p("Start,End,Name,tag1\n1,2\n").notes.len(), 1);
        assert!(p("Start,End,Name\n1,2\n").notes.is_empty());
        // `start,end` lower case is not LosslessCut's header: a bad time.
        assert_eq!(errs("start,end\n1,2\n", false)[0].0, 1);
    }

    #[test]
    fn both_time_forms_empty_ends_and_undefined() {
        let l = p("Start,End,Name\n00:01:54.612,00:03:09.053,a\n114.612,200,b\n200.5,,c\n300,undefined,d\n");
        let got: Vec<_> = l.entries.iter().map(|e| (e.start.clone(), e.end.clone())).collect();
        assert_eq!(
            got,
            [
                (ms(114_612), EntryEnd::At(ms(189_053))),
                (ms(114_612), EntryEnd::At(ms(200_000))),
                (ms(200_500), EntryEnd::EndOfMedia),
                (ms(300_000), EntryEnd::EndOfMedia),
            ]
        );
        assert_eq!(l.entries[3].origin.to_string(), "/w/llc.csv:5");
    }

    /// Story 4 scenario 4: names exactly as LosslessCut wrote them.
    #[test]
    fn quoted_names_bom_and_crlf() {
        let l = p(
            "\u{feff}Start,End,Name\r\n1,2,\"a, \"\"b\"\"\"\r\n3,4, spaced \r\n5,6,\"two\nlines\"\r\n7,8,\r\n",
        );
        let names: Vec<_> = l.entries.iter().map(|e| e.name.clone()).collect();
        assert_eq!(
            names,
            [Some("a, \"b\"".into()), Some(" spaced ".into()), Some("two\nlines".into()), None]
        );
        assert_eq!(l.entries[3].origin.to_string(), "/w/llc.csv:6");
    }

    #[test]
    fn bad_rows_are_refused_with_their_lines_in_one_pass() {
        let e = errs("Start,End,Name\nabc,2\n5,5\n1,2,ok\n7,3\n1,2,a\"b\n\"x\"y,2\n0:00:01:00,2\n", false);
        assert_eq!(e.iter().map(|x| x.0).collect::<Vec<_>>(), [2, 3, 5, 6, 7, 8], "{e:?}");
        assert!(e[0].1.contains("is not a time"), "{e:?}");
        assert!(e[1].1.contains("not after"), "{e:?}");
        assert!(e[3].1.contains("quote in an unquoted field"), "{e:?}");
        assert!(e[4].1.contains("after a closing quote"), "{e:?}");
    }

    /// Senior review 006 US4 L3, L5, L6.
    #[test]
    fn late_headers_old_mac_lines_and_trimmed_messages() {
        let l = p("\n\nStart,End,Name\n1,2,a\n");
        assert_eq!(l.entries[0].origin.to_string(), "/w/llc.csv:4");
        let e = errs("Start,End,Name\r1,2,a\r3,4,b\r", false);
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].1.contains("carriage return alone"), "{e:?}");
        let e = errs("Start,End,Name\n 10 , 5 \n", false);
        assert!(e[0].1.contains("the end 5 is not after the start 10"), "{e:?}");
    }

    #[test]
    fn a_header_without_rows_and_an_unclosed_quote() {
        assert!(errs("Start,End,Name\n\n", false)[0].1.contains("header but no segments"));
        assert!(errs("", false)[0].1.contains("no segments"));
        let e = errs("Start,End,Name\n1,2,\"open\n3,4\n", false);
        assert_eq!(e[0].0, 2);
        assert!(e[0].1.contains("never closed"));
    }

    #[test]
    fn frames() {
        let l = parse(Path::new("/w/llc.csv"), "Start,End,Name\n0,155,a\n200,,b\n", true).unwrap();
        assert_eq!(l.kind, CutListKind::LosslessCutFrames);
        assert_eq!(l.entries[0].start, TimeRef::Frame(0));
        assert_eq!(l.entries[0].end, EntryEnd::At(TimeRef::Frame(155)));
        assert_eq!(l.entries[1].end, EntryEnd::EndOfMedia);
        let e = errs("0.5,2\n-1,2\n3,1\n999999999999,1000000000000\n", true);
        assert_eq!(e.iter().map(|x| x.0).collect::<Vec<_>>(), [1, 2, 3, 4, 4], "{e:?}");
    }

    /// Security review 006 US4 M1, M2, L3, L4.
    #[test]
    fn hostile_files_stay_small() {
        let t = std::time::Instant::now();
        let e = errs(&"a,\n".repeat(5_000_000), false);
        assert_eq!(e.len(), MAX_ISSUES + 1);
        assert!(e.last().unwrap().1.contains("reading stopped"), "{:?}", e.last());
        let e = errs(&"1,2\n".repeat(4_000_000), false);
        assert!(e[0].1.contains("more than 50000 segments"), "{e:?}");
        assert!(errs(&",".repeat(5000), false)[0].1.contains("columns"));
        assert!(errs(&"\n".repeat(1_000_000), false)[0].1.contains("no segments"));
        let e = errs(&format!("{},1\n", "9".repeat(100_000)), true);
        assert!(e[0].1.len() < 120, "{}", e[0].1.len());
        assert!(t.elapsed() < std::time::Duration::from_secs(20), "{:?}", t.elapsed());
        assert_eq!(p("1,2,..\n").entries[0].name.as_deref(), Some("clip"));
    }

    #[test]
    fn hostile_cells_are_reported_not_panicked() {
        let long = "é".repeat(100_000);
        let e = errs(&format!("{long},1\n"), false);
        assert!(e[0].1.chars().count() < 100, "{}", e[0].1.len());
    }
}
