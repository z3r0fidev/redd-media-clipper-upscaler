//! YouTube chapter text (FR-007, research R7, contracts/cut-list-formats.md): one chapter per
//! line, a time then a title. Each chapter ends at the next start; the last at the end of the
//! video. Only read when named (`--list-kind youtube`): it is never guessed (FR-011).

use std::path::Path;

use super::{
    CutEntry, CutList, CutListKind, EntryEnd, MAX_ENTRIES, display_safe, entry_name, issues_full, line_issue,
    read_text,
};
use crate::plan::Issue;
use crate::request::Origin;
use crate::time::{TimeRef, Ts};

/// YouTube's own rules, kept as warnings: rmedia cuts, it doesn't upload (research R7).
const MIN_CHAPTERS: usize = 3;
const MIN_CHAPTER: Ts = Ts::from_micros(10_000_000);
const MAX_SHORT_WARNINGS: usize = 10;

/// Reads a chapter text file: at most 16 MiB of UTF-8 (a BOM is dropped).
pub fn load(path: &Path) -> Result<CutList, Vec<Issue>> {
    parse(path, &read_text(path, "the chapter text")?)
}

/// Parses chapter text. Every bad line is reported in one pass (FR-012).
pub fn parse(path: &Path, text: &str) -> Result<CutList, Vec<Issue>> {
    let mut issues = Vec::new();
    let mut chapters: Vec<(usize, Ts, String)> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        if issues_full(&mut issues, path) {
            break;
        }
        let n = i + 1;
        let raw = if i == 0 { raw.trim_start_matches('\u{feff}') } else { raw };
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        match line(t) {
            Ok((at, title)) => {
                if let Some((prev_line, prev, _)) = chapters.last()
                    && at <= *prev
                {
                    issues.push(line_issue(
                        path,
                        n,
                        format!(
                            "{} is not after {} (line {prev_line}): chapter times must increase",
                            at, prev
                        ),
                    ));
                    continue;
                }
                if chapters.len() == MAX_ENTRIES {
                    issues.push(line_issue(path, n, format!("more than {MAX_ENTRIES} chapters")));
                    break;
                }
                chapters.push((n, at, title));
            }
            Err(msg) => issues.push(line_issue(path, n, msg)),
        }
    }
    if issues.is_empty() && chapters.is_empty() {
        issues.push(line_issue(path, 0, "the chapter text has no chapters".into()));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let origin = |line: usize| Origin::Line { file: path.to_path_buf(), line };
    let mut warnings = Vec::new();
    if let Some((n, first, _)) = chapters.first()
        && *first != Ts::ZERO
    {
        warnings.push((
            origin(*n),
            format!("the first chapter starts at {first}, not 0:00 (YouTube needs 0:00)"),
        ));
    }
    if chapters.len() < MIN_CHAPTERS {
        warnings.push((
            origin(chapters[0].0),
            format!("{} chapter(s); YouTube shows chapters only from {MIN_CHAPTERS}", chapters.len()),
        ));
    }
    let mut entries = Vec::with_capacity(chapters.len());
    let mut short = 0;
    for (k, (n, at, title)) in chapters.iter().enumerate() {
        let end = match chapters.get(k + 1) {
            Some((_, next, _)) => {
                if *next - *at < MIN_CHAPTER {
                    // At most ten, then a count (security review 006 US4 L5).
                    short += 1;
                    if short <= MAX_SHORT_WARNINGS {
                        warnings.push((
                            origin(*n),
                            format!("the chapter is {}, shorter than YouTube's 10 s", (*next - *at)),
                        ));
                    }
                }
                EntryEnd::At(TimeRef::Clock(*next))
            }
            None => EntryEnd::EndOfMedia,
        };
        if k + 1 == chapters.len() && short > MAX_SHORT_WARNINGS {
            warnings
                .push((origin(*n), format!("and {} more chapters under 10 s", short - MAX_SHORT_WARNINGS)));
        }
        entries.push(CutEntry {
            start: TimeRef::Clock(*at),
            end,
            name: entry_name(title),
            // Entries name their list kind (contracts/json-output.md › `list_line`).
            origin: Origin::ListLine { file: path.to_path_buf(), line: *n, list_kind: CutListKind::YouTube },
            note: None,
            identity: None,
            speed: None,
        });
    }
    Ok(CutList {
        kind: CutListKind::YouTube,
        file: path.to_path_buf(),
        title: None,
        entries,
        skipped: Vec::new(),
        fcm: None,
        notes: Vec::new(),
        warnings,
        edl_source: None,
    })
}

/// `[(` time `)]` separator title. The separator is whitespace and any of `- – — : |`.
fn line(t: &str) -> Result<(Ts, String), String> {
    let no_time = || {
        format!(
            "{:?} does not start with a time: chapter lines are `0:00 Title`",
            display_safe(&t.chars().take(40).collect::<String>())
        )
    };
    let (open, rest) = match t.strip_prefix(['(', '[']) {
        Some(r) => (true, r),
        None => (false, t),
    };
    let len = rest.find(|c: char| !(c.is_ascii_digit() || c == ':' || c == '.')).unwrap_or(rest.len());
    // `0:00: Intro` and `0:00. Intro`: the trailing `:` or `.` belongs to the separator.
    let token = rest[..len].trim_end_matches([':', '.']);
    if token.is_empty() {
        return Err(no_time());
    }
    let at = time(token).ok_or_else(no_time)?;
    let mut rest = &rest[token.len()..];
    if open {
        rest = rest.strip_prefix([')', ']']).ok_or_else(|| format!("{token}: the bracket is not closed"))?;
    }
    // The separator: whitespace, and at most one of `- – — : | .` standing alone (followed by
    // whitespace or the end), so `0:00 -5 degrees` keeps its minus (senior review 006 US4 L2).
    let spaced = rest.trim_start();
    let had_space = spaced.len() < rest.len();
    let mark = spaced
        .chars()
        .next()
        .filter(|c| matches!(c, '-' | '–' | '—' | ':' | '|' | '.'))
        .map(|c| &spaced[c.len_utf8()..])
        .filter(|after| after.is_empty() || after.starts_with(char::is_whitespace));
    let title = match mark {
        Some(after) => after,
        None if had_space || rest.is_empty() => spaced,
        None => return Err(format!("{token} needs a space or a dash before the title")),
    };
    Ok((at, title.trim().to_owned()))
}

/// `M:SS`, `H:MM:SS`, each with an optional fraction of a second. Hours and minutes are
/// bounded so a hostile number can't overflow.
fn time(s: &str) -> Option<Ts> {
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.as_slice() {
        [m, s] => ("0", *m, *s),
        [h, m, s] if m.len() == 2 => (*h, *m, *s),
        _ => return None,
    };
    let (whole, frac) = sec.split_once('.').unwrap_or((sec, ""));
    let digits =
        |x: &str, max: usize| !x.is_empty() && x.len() <= max && x.bytes().all(|b| b.is_ascii_digit());
    if !digits(h, 4) || !digits(m, 5) || whole.len() != 2 || !digits(whole, 2) {
        return None;
    }
    if !frac.is_empty() && !digits(frac, 6) || sec.ends_with('.') {
        return None;
    }
    let (h, m, s): (i64, i64, i64) = (h.parse().ok()?, m.parse().ok()?, whole.parse().ok()?);
    if s >= 60 || (parts.len() == 3 && m >= 60) {
        return None;
    }
    let us = format!("{frac:0<6}").parse::<i64>().ok()?;
    Some(Ts::from_micros(((h * 60 + m) * 60 + s) * 1_000_000 + us))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::Origin;

    fn p(text: &str) -> CutList {
        parse(Path::new("/w/yt.txt"), text).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn errs(text: &str) -> Vec<(usize, String)> {
        parse(Path::new("/w/yt.txt"), text)
            .expect_err("refused")
            .into_iter()
            .map(|i| match i.origin {
                Origin::Line { line, .. } => (line, i.message),
                _ => (0, i.message),
            })
            .collect()
    }

    fn secs(s: i64) -> TimeRef {
        TimeRef::Clock(Ts::from_micros(s * 1_000_000))
    }

    fn summary(l: &CutList) -> Vec<(TimeRef, EntryEnd, Option<&str>)> {
        l.entries.iter().map(|e| (e.start.clone(), e.end.clone(), e.name.as_deref())).collect()
    }

    /// Story 4 scenario 1.
    #[test]
    fn three_chapters_end_at_the_next_start() {
        let l = p("0:00 Intro\n1:30 Setup\n12:05 Result\n");
        assert_eq!(
            summary(&l),
            [
                (secs(0), EntryEnd::At(secs(90)), Some("Intro")),
                (secs(90), EntryEnd::At(secs(725)), Some("Setup")),
                (secs(725), EntryEnd::EndOfMedia, Some("Result")),
            ]
        );
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(
            l.entries[1].origin,
            Origin::ListLine { file: "/w/yt.txt".into(), line: 2, list_kind: CutListKind::YouTube }
        );
    }

    #[test]
    fn brackets_and_separators() {
        let l = p(
            "00:00 - Intro\n[0:20] Two\n(0:40) Three\n1:02:03 | Q&A\n1:03:00 – en\n1:04:00 — em\n1:05:00: colon\n1:06:00.5 frac\n",
        );
        let names: Vec<_> = l.entries.iter().map(|e| e.name.as_deref().unwrap()).collect();
        assert_eq!(names, ["Intro", "Two", "Three", "Q&A", "en", "em", "colon", "frac"]);
        assert_eq!(l.entries[3].start, secs(3723));
        assert_eq!(l.entries[7].start, TimeRef::Clock(Ts::from_micros(3_960_500_000)));
    }

    /// Senior review 006 US4 M1 and L2: `0:00. Intro` is read; a title's own leading dash stays.
    #[test]
    fn dotted_times_and_titles_starting_with_a_mark() {
        let l = p("0:00. Intro\n0:20 -5 degrees\n0:40 -- x\n1:00 —\n1:20 |pipe\n");
        let names: Vec<_> = l.entries.iter().map(|e| e.name.clone()).collect();
        assert_eq!(
            names,
            [
                Some("Intro".into()),
                Some("-5 degrees".into()),
                Some("-- x".into()),
                None,
                Some("|pipe".into())
            ]
        );
        assert!(parse(Path::new("/w/yt.txt"), "0:00-Intro\n").is_err());
    }

    #[test]
    fn lines_without_a_leading_time_are_refused_with_their_lines() {
        let e = errs("0:00 Intro\nIntro 0:00\n\nhello\n1:00 ok\n");
        assert_eq!(e.iter().map(|x| x.0).collect::<Vec<_>>(), [2, 4]);
        assert!(e[0].1.contains("does not start with a time"), "{e:?}");
    }

    #[test]
    fn bad_times_are_refused() {
        for bad in
            ["0:60 x", "1:75:00 x", "0:0 x", "99999999:00 x", "1:2:3 x", "0:00x", "[0:00 x", "0:00.1234567 x"]
        {
            assert!(parse(Path::new("/w/yt.txt"), bad).is_err(), "{bad}");
        }
        assert_eq!(p("75:00 long").entries[0].start, secs(4500));
    }

    /// Story 4 scenario 2.
    #[test]
    fn times_out_of_order_are_refused() {
        let e = errs("0:00 a\n2:00 b\n1:00 c\n1:00 d\n3:00 e\n");
        assert_eq!(e.iter().map(|x| x.0).collect::<Vec<_>>(), [3, 4]);
        assert!(e[0].1.contains("must increase"), "{e:?}");
    }

    #[test]
    fn the_three_warnings() {
        let l = p("\n0:05 a\n\n0:10 b\n");
        let w: Vec<_> = l.warnings.iter().map(|(o, m)| (o.clone(), m.as_str())).collect();
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w[0].1.contains("not 0:00"));
        assert!(w[1].1.contains("2 chapter(s)"));
        assert!(w[2].1.contains("shorter than"));
        assert_eq!(w[2].0, Origin::Line { file: "/w/yt.txt".into(), line: 2 });
        assert_eq!(l.entries.len(), 2);
    }

    #[test]
    fn an_empty_title_falls_back_and_a_bom_is_dropped() {
        let l = p("\u{feff}0:00\r\n0:30 -\r\n1:00 b\r\n");
        assert_eq!(
            l.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>(),
            [None, None, Some("b".into())]
        );
    }

    /// Security review 006 US4 M1, L4, L5.
    #[test]
    fn hostile_files_stay_small() {
        let e = errs(&"x\n".repeat(8_000_000));
        assert_eq!(e.len(), crate::cutlist::MAX_ISSUES + 1);
        assert!(e.last().unwrap().1.contains("reading stopped"));
        let many: String = (0..40).map(|i| format!("0:{i:02} c{i}\n")).collect();
        let l = p(&many);
        assert_eq!(l.warnings.len(), 10 + 1, "{:?}", l.warnings.last());
        assert!(l.warnings[10].1.contains("and 29 more"));
        assert_eq!(p("0:00 ..\n0:20 ok\n").entries[0].name.as_deref(), Some("clip"));
    }

    #[test]
    fn empty_text_is_refused() {
        assert!(errs("\n\n")[0].1.contains("no chapters"));
    }

    #[test]
    fn hostile_text_is_reported_not_panicked() {
        let long = "é".repeat(100_000);
        let e = errs(&format!("{long}\n0:00 {long}\n"));
        assert_eq!(e.len(), 1);
        assert!(e[0].1.chars().count() < 120, "{}", e[0].1.len());
    }
}
