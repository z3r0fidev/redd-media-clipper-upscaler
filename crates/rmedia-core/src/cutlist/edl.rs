//! CMX3600 EDL import: events, FCM state, transitions and source matching (research R4).
//!
//! An EDL is parsed completely before anything runs (FR-012): every bad line is reported with
//! its line number in one pass. Events are cut over their source in–out range (absolute source
//! timecode, out exclusive); record times are ignored.

use std::collections::BTreeSet;
use std::path::Path;

use super::{CutEntry, CutList, CutListKind, EntryEnd, EntryNote, Fcm, SkippedEntry, display_safe};
use crate::error::{IssueCode, SkipCode};
use crate::plan::{Issue, Severity};
use crate::request::Origin;
use crate::time::{TimeRef, Timecode};

/// The largest event number accepted (CMX3600 uses three digits; some tools write more).
const MAX_EVENT: u32 = 999_999;
/// The largest transition duration accepted, in frames.
const MAX_TRANSITION: u32 = 99_999;
/// The most event lines an EDL may have (a 16 MiB file could hold about 300,000; real ones hold
/// hundreds). Each becomes a planned job per input (security review 006 US3 M2).
pub const MAX_EVENTS: usize = 50_000;

/// The first 24 characters of a token, for messages (never splits a character).
fn excerpt(s: &str) -> String {
    display_safe(&s.chars().take(24).collect::<String>()).into_owned()
}

/// Reads an EDL file: at most 16 MiB of UTF-8 (a BOM is dropped).
pub fn load(path: &Path) -> Result<CutList, Vec<Issue>> {
    parse(path, &super::read_text(path, "the EDL")?)
}

/// A transition field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trans {
    Cut,
    Dissolve(u32),
    Wipe(u32),
    Key,
}

/// One event line, before assembly.
#[derive(Debug)]
struct Line {
    line: usize,
    event: u32,
    reel: String,
    video: bool,
    trans: Trans,
    src_in: Timecode,
    src_out: Timecode,
    comments: Comments,
    speed: Option<String>,
}

impl Line {
    fn reversed(&self) -> bool {
        self.src_out.ordinal() < self.src_in.ordinal()
    }
}

#[derive(Debug, Default)]
struct Comments {
    from_clip_name: Option<String>,
    to_clip_name: Option<String>,
    from_file: Option<String>,
}

/// Parses EDL text. Every malformed line is reported, with its number, in one pass.
pub fn parse(path: &Path, text: &str) -> Result<CutList, Vec<Issue>> {
    let mut issues = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut title = None;
    let mut first_fcm = None;
    // `None` until an `FCM:` line: then a `;` before the frames means drop-frame (senior
    // review 006 US3 M4: some exports have no FCM line).
    let mut fcm: Option<Fcm> = None;
    let mut notes = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        if super::issues_full(&mut issues, path) {
            break;
        }
        let n = i + 1;
        let raw = if i == 0 { raw.trim_start_matches('\u{feff}') } else { raw };
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let upper = t.to_ascii_uppercase();
        if let Some(rest) = strip_prefix_ci(t, "TITLE:") {
            title = Some(display_safe(rest.trim()).into_owned());
        } else if upper.starts_with("FCM:") {
            let mode = upper.strip_prefix("FCM:").unwrap_or_default().trim();
            match mode {
                "NON-DROP FRAME" | "NON DROP FRAME" | "NON-DROP" | "NDF" => fcm = Some(Fcm::NonDrop),
                "DROP FRAME" | "DROP" | "DF" => fcm = Some(Fcm::Drop),
                _ => issues.push(issue(path, n, format!("unknown frame-code mode {:?}", excerpt(t)))),
            }
            if let Some(f) = fcm {
                first_fcm.get_or_insert(f);
            }
        } else if let Some(c) = t.strip_prefix('*') {
            if let Some(last) = lines.last_mut() {
                comment(&mut last.comments, c.trim());
            }
        } else if upper.split_whitespace().next() == Some("M2") {
            // `M2 reel speed timecode`: the speed applies to the event before. One that can't be
            // read is a note, like other lines rmedia doesn't use (senior review 006 US3 L2).
            match (t.split_whitespace().nth(2), lines.last_mut()) {
                (Some(speed), Some(last)) if speed.parse::<f64>().is_ok_and(f64::is_finite) => {
                    last.speed = Some(speed.to_owned());
                }
                (_, None) => {}
                _ => notes.push(format!("line {n}: an M2 line without a readable speed was ignored")),
            }
        } else if t.as_bytes()[0].is_ascii_digit() {
            if lines.len() == MAX_EVENTS {
                issues.push(issue(path, n, format!("the EDL has more than {MAX_EVENTS} events")));
                break;
            }
            match event_line(t, n, fcm) {
                Ok(l) => {
                    if fcm == Some(Fcm::NonDrop)
                        && t.contains(';')
                        && notes.iter().all(|x: &String| !x.contains("';'"))
                    {
                        notes.push(format!(
                            "line {n}: ';' in a non-drop-frame EDL; the FCM line decides, so it is read as non-drop"
                        ));
                    }
                    lines.push(l)
                }
                Err(msg) => issues.push(issue(path, n, msg)),
            }
        }
        // Anything else (SPLIT, LOC, AUD, ASC_…, >>>) is ignored.
    } // A source out before the source in is a reverse retime, explained by an `M2` line (then
    // `EDL_SPEED_CHANGE`); without one the event is malformed (senior review 006 US3 M1).
    for l in lines.iter().filter(|l| l.reversed() && l.speed.is_none()) {
        issues.push(issue(
            path,
            l.line,
            format!("event {}: the source out {} is before the source in {}", l.event, l.src_out, l.src_in),
        ));
    }
    if !issues.is_empty() {
        issues.sort_by_key(|i| match i.origin {
            Origin::Line { line, .. } => line,
            _ => usize::MAX,
        });
        return Err(issues);
    }
    let (entries, skipped) = assemble(path, lines);
    if entries.is_empty() && skipped.is_empty() {
        return Err(vec![issue(path, 0, "the EDL has no events".into())]);
    }
    Ok(CutList {
        kind: CutListKind::Edl,
        file: path.to_path_buf(),
        title,
        entries,
        skipped,
        fcm: first_fcm,
        notes,
        warnings: Vec::new(),
        edl_source: None,
    })
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix))
    .then(|| &s[prefix.len()..])
}

fn comment(c: &mut Comments, text: &str) {
    let value = |rest: &str| Some(display_safe(rest.trim()).into_owned()).filter(|v| !v.is_empty());
    if let Some(r) = strip_prefix_ci(text, "FROM CLIP NAME:") {
        c.from_clip_name = value(r);
    } else if let Some(r) = strip_prefix_ci(text, "TO CLIP NAME:") {
        c.to_clip_name = value(r);
    } else if let Some(r) = strip_prefix_ci(text, "FROM FILE:")
        .or_else(|| strip_prefix_ci(text, "SOURCE FILE:"))
        .or_else(|| strip_prefix_ci(text, "FROM CLIP:"))
    {
        c.from_file = value(r);
    }
}

/// `event reel channel transition [dur] srcIn srcOut recIn recOut`.
fn event_line(t: &str, n: usize, fcm: Option<Fcm>) -> Result<Line, String> {
    let f: Vec<&str> = t.split_whitespace().collect();
    let event = number(f[0], MAX_EVENT).map_err(|e| format!("event number {e}"))?;
    if f.len() < 8 {
        return Err(format!("event {event}: expected at least 8 fields, found {}", f.len()));
    }
    let (reel, channel) = (f[1], f[2]);
    let mut k = 3;
    let mut code = f[k].to_ascii_uppercase();
    k += 1;
    // A key may be written `K B` / `K O` (background, overlay).
    if code == "K" && matches!(f.get(k).map(|s| s.to_ascii_uppercase()).as_deref(), Some("B" | "O")) {
        code.push_str(&f[k].to_ascii_uppercase());
        k += 1;
    } // A length follows D, W and K; some exporters also write `C 000` (senior review 006 US3 L5).
    let mut duration = None;
    if f.len() - k == 5 {
        duration =
            Some(number(f[k], MAX_TRANSITION).map_err(|e| format!("event {event}: transition length {e}"))?);
        k += 1;
    }
    if f.len() - k != 4 {
        return Err(format!(
            "event {event}: expected 8 fields (9 with a transition length), found {}",
            f.len()
        ));
    }
    let trans = match code.as_str() {
        "C" => Trans::Cut,
        "D" => Trans::Dissolve(duration.ok_or_else(|| format!("event {event}: a dissolve needs a length"))?),
        "K" | "KB" | "KO" => Trans::Key,
        w if w.starts_with('W') && w[1..].bytes().all(|b| b.is_ascii_digit()) && w.len() > 1 => {
            Trans::Wipe(duration.ok_or_else(|| format!("event {event}: a wipe needs a length"))?)
        }
        other => return Err(format!("event {event}: unknown transition {:?}", display_safe(other))),
    };
    let tc = |s: &str| {
        let drop = match fcm {
            Some(f) => f == Fcm::Drop,
            None => s.contains(';'),
        };
        timecode(s, drop).map_err(|e| format!("event {event}: {e}"))
    };
    let (src_in, src_out) = (tc(f[k])?, tc(f[k + 1])?);
    tc(f[k + 2])?;
    tc(f[k + 3])?;
    let channel = channel.to_ascii_uppercase();
    Ok(Line {
        line: n,
        event,
        reel: display_safe(reel).into_owned(),
        video: channel.contains('V') || channel == "B",
        trans,
        src_in,
        src_out,
        comments: Comments::default(),
        speed: None,
    })
}

fn number(s: &str, max: u32) -> Result<u32, String> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("{:?} is not a number", display_safe(s)));
    }
    s.parse::<u64>()
        .ok()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v <= max)
        .ok_or_else(|| format!("{} is larger than {max}", excerpt(s)))
}

/// `HH:MM:SS?FF`, where `?` is `:`, `;` or `.`: the separator is ignored and `FCM` decides
/// (research R4 decision 2). Frames are checked against the video's rate when planned.
fn timecode(s: &str, drop: bool) -> Result<Timecode, String> {
    let bad = || format!("{:?} is not timecode (HH:MM:SS:FF)", excerpt(s));
    let parts: Vec<&str> = s.split([':', ';', '.']).collect();
    if parts.len() != 4
        || parts.iter().any(|p| p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(bad());
    }
    let v: Vec<u16> = parts.iter().map(|p| p.parse().unwrap_or(u16::MAX)).collect();
    if v[0] > 23 || v[1] > 59 || v[2] > 59 || parts[..3].iter().any(|p| p.len() != 2) {
        return Err(bad());
    }
    Ok(Timecode::from_parts(v[0] as u8, v[1] as u8, v[2] as u8, v[3], drop))
}

/// A sortable value for comparing timecodes of one event (they share the FCM).
trait Ordinal {
    fn ordinal(&self) -> (u8, u8, u8, u16);
}
impl Ordinal for Timecode {
    fn ordinal(&self) -> (u8, u8, u8, u16) {
        (self.hours, self.minutes, self.seconds, self.frames)
    }
}

fn is_generator(reel: &str) -> bool {
    ["BL", "BLACK", "BARS"].iter().any(|g| reel.eq_ignore_ascii_case(g))
}

/// Turns event lines into entries and skips (research R4, "Skip codes").
fn assemble(path: &Path, lines: Vec<Line>) -> (Vec<CutEntry>, Vec<SkippedEntry>) {
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && lines[j].event == lines[i].event {
            j += 1;
        }
        let group = &lines[i..j];
        // Comments may follow either line of a two-line transition: they describe the group.
        let from_name = group.iter().find_map(|l| l.comments.from_clip_name.clone());
        let to_name = group.iter().find_map(|l| l.comments.to_clip_name.clone());
        let from_file = group.iter().find_map(|l| l.comments.from_file.clone());
        let transition_pair = group.len() == 2
            && group[0].trans == Trans::Cut
            && matches!(group[1].trans, Trans::Dissolve(_) | Trans::Wipe(_));
        for (k, l) in group.iter().enumerate() {
            let incoming = matches!(l.trans, Trans::Dissolve(_) | Trans::Wipe(_));
            let outgoing = transition_pair && k == 0; // In a pair, FROM names the outgoing clip and TO the incoming one, except: after black
            // or bars the FROM can only be the incoming clip; and a tool that writes FROM after
            // each line names each line (senior review 006 US3 M2).
            let from_black = transition_pair && is_generator(&group[0].reel);
            let per_line = transition_pair && group[0].comments.from_clip_name.is_some();
            let clip_name = if incoming && transition_pair {
                to_name
                    .clone()
                    .or_else(|| per_line.then(|| l.comments.from_clip_name.clone()).flatten())
                    .or_else(|| from_black.then(|| from_name.clone()).flatten())
            } else if incoming {
                to_name.clone().or_else(|| from_name.clone())
            } else if per_line {
                l.comments.from_clip_name.clone()
            } else {
                from_name.clone()
            };
            let origin = Origin::EdlEvent {
                file: path.to_path_buf(),
                line: l.line,
                event: l.event,
                reel: l.reel.clone(),
                clip_name: clip_name.clone(),
            };
            let zero = l.src_in.ordinal() == l.src_out.ordinal();
            let skip = if !l.video {
                Some(SkipCode::EdlAudioOnly)
            } else if is_generator(&l.reel) {
                Some(SkipCode::EdlGenerator)
            } else if l.trans == Trans::Key {
                Some(SkipCode::EdlKey)
            } else if l.reversed() {
                Some(SkipCode::EdlSpeedChange)
            } else if zero && outgoing {
                Some(SkipCode::EdlTransitionOutgoing)
            } else if zero {
                Some(SkipCode::EdlZeroLength)
            } else {
                None
            };
            if let Some(code) = skip {
                skipped.push(SkippedEntry::new(origin, code));
                continue;
            }
            let note = match l.trans {
                Trans::Dissolve(frames) => Some(EntryNote::Dissolve { frames }),
                Trans::Wipe(frames) => Some(EntryNote::Wipe { frames }),
                _ => None,
            };
            // The source identity (R4): the clip name, then the file name, then the reel.
            let identity = clip_name
                .clone()
                .or_else(|| {
                    (!incoming || !transition_pair || from_black).then(|| from_file.clone()).flatten()
                })
                .unwrap_or_else(|| l.reel.clone());
            entries.push(CutEntry {
                start: TimeRef::Timecode(l.src_in.clone()),
                end: EntryEnd::At(TimeRef::Timecode(l.src_out.clone())),
                name: Some(clip_name.as_deref().map_or_else(|| format!("event {:03}", l.event), output_name)),
                origin,
                note,
                identity: Some(identity),
                speed: l.speed.clone(),
            });
        }
        i = j;
    }
    (entries, skipped)
}

/// A clip name for the output file: editors write the source's file name as the clip name, so
/// a file-name extension (three or four letters and digits, with a letter) is dropped
/// (`A001C003.mov` → `A001C003`), and so is a path.
fn output_name(clip_name: &str) -> String {
    let base = base_name(clip_name).trim_matches('.');
    if base.is_empty() {
        // `.` or `..` would make an output template of `{name}` alone invalid.
        return "clip".to_owned();
    }
    stem(base).to_owned()
}

/// The entries of `list` that belong to `video` (research R4, Clarification 1).
#[derive(Debug, Default, PartialEq)]
pub struct Selection {
    pub kept: Vec<CutEntry>,
    pub skipped: Vec<SkippedEntry>,
    /// With several inputs and one source identity that this video doesn't match: the identity.
    /// The plan refuses the EDL if no input matches it (senior review M7).
    pub unmatched_single: Option<String>,
}

/// Picks the events for `video`. `inputs` is the number of videos the EDL is applied to.
pub fn select_events(
    list: &CutList,
    video: &Path,
    inputs: usize,
    edl_source: Option<&str>,
) -> Result<Selection, String> {
    let ids: BTreeSet<String> =
        list.entries.iter().filter_map(|e| e.identity.as_deref()).map(str::to_lowercase).collect();
    let listed = || list_identities(list);
    let split = |keep: &dyn Fn(&str) -> bool| {
        let mut s = Selection::default();
        for e in &list.entries {
            if keep(e.identity.as_deref().unwrap_or_default()) {
                s.kept.push(e.clone());
            } else {
                s.skipped.push(SkippedEntry::new(e.origin.clone(), SkipCode::EdlOtherSource));
            }
        }
        s
    };
    if let Some(want) = edl_source {
        let s = split(&|id: &str| same_name(id, want));
        if s.kept.is_empty() {
            return Err(format!(
                "--edl-source {:?} matches no event of {}; its sources are {}",
                display_safe(want),
                list.file.display(),
                listed()
            ));
        }
        return Ok(s);
    }
    match ids.len() {
        0 => Ok(Selection::default()),
        1 if inputs <= 1 => Ok(split(&|_: &str| true)),
        1 => {
            let id = ids.into_iter().next().expect("one");
            if matches_video(&id, video) {
                Ok(split(&|_: &str| true))
            } else {
                let mut s = split(&|_: &str| false);
                s.unmatched_single = list.entries.first().and_then(|e| e.identity.clone());
                Ok(s)
            }
        }
        _ => {
            let s = split(&|id: &str| matches_video(id, video));
            if s.kept.is_empty() {
                return Err(format!(
                    "no event of {} is for {}; its sources are {} (pick one with --edl-source)",
                    list.file.display(),
                    video.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
                    listed()
                ));
            }
            Ok(s)
        }
    }
}

/// The distinct source identities in event order (any case counted once), at most `max`: what
/// the desktop offers to choose from.
pub fn source_names(list: &CutList, max: usize) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    list.entries
        .iter()
        .filter_map(|e| e.identity.as_deref())
        .filter(|id| seen.insert(id.to_lowercase()))
        .take(max)
        .map(|id| display_safe(id).into_owned())
        .collect()
}

/// The distinct source identities, quoted, in event order: at most ten, then how many more.
pub fn list_identities(list: &CutList) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut shown = Vec::new();
    let mut more = 0usize;
    for id in list.entries.iter().filter_map(|e| e.identity.as_deref()) {
        if seen.insert(id.to_lowercase()) {
            if shown.len() < 10 {
                shown.push(format!("{id:?}"));
            } else {
                more += 1;
            }
        }
    }
    let mut out = shown.join(", ");
    if more > 0 {
        out.push_str(&format!(" and {more} more"));
    }
    out
}

/// The last path component of a name that may be a path (`C:\media\a.mov`, `/x/a.mov`).
fn base_name(s: &str) -> &str {
    s.trim().rsplit(['/', '\\']).next().unwrap_or(s)
}

/// Video and image-sequence extensions editors write in clip names (senior review 006 US3 L4:
/// only these are dropped, so `Dr.Who` stays whole).
const MEDIA_EXTENSIONS: [&str; 22] = [
    "mov", "mp4", "m4v", "mkv", "mxf", "avi", "mts", "m2ts", "ts", "webm", "r3d", "braw", "ari", "dng",
    "mpg", "mpeg", "wmv", "flv", "3gp", "dv", "crm", "y4m",
];

fn stem(s: &str) -> &str {
    match s.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty() && MEDIA_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)) =>
        {
            stem
        }
        _ => s,
    }
}

/// Names match case-insensitively, with or without an extension on either side.
fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (base_name(a), base_name(b));
    a.eq_ignore_ascii_case(b)
        || stem(a).eq_ignore_ascii_case(b)
        || a.eq_ignore_ascii_case(stem(b))
        || stem(a).eq_ignore_ascii_case(stem(b))
}

fn matches_video(identity: &str, video: &Path) -> bool {
    video.file_name().is_some_and(|f| same_name(identity, &f.to_string_lossy()))
}

fn issue(path: &Path, line: usize, message: String) -> Issue {
    Issue {
        severity: Severity::Error,
        code: IssueCode::InvalidInput,
        origin: if line == 0 { Origin::Cli } else { Origin::Line { file: path.to_path_buf(), line } },
        message: if line == 0 { format!("{}: {message}", path.display()) } else { message },
        detail: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn p(text: &str) -> CutList {
        parse(Path::new("/w/cuts.edl"), text).unwrap_or_else(|e| panic!("{e:?}"))
    }
    fn errs(text: &str) -> Vec<(usize, String)> {
        parse(Path::new("/w/cuts.edl"), text)
            .unwrap_err()
            .into_iter()
            .map(|i| match i.origin {
                Origin::Line { line, .. } => (line, i.message),
                _ => (0, i.message),
            })
            .collect()
    }
    fn codes(l: &CutList) -> Vec<(u32, &'static str)> {
        l.skipped
            .iter()
            .map(|s| match &s.origin {
                Origin::EdlEvent { event, .. } => (*event, s.code.as_str()),
                _ => unreachable!(),
            })
            .collect()
    }
    fn tc(e: &EntryEnd) -> String {
        match e {
            EntryEnd::At(TimeRef::Timecode(t)) => t.to_string(),
            other => panic!("{other:?}"),
        }
    }

    /// The OTIO dissolve sample (research R4).
    const DISSOLVE: &str = "TITLE: dissolve test\r\nFCM: NON-DROP FRAME\r\n\r\n\
001  ZZ100_50 V     C        01:00:04:05 01:00:04:14 01:00:00:00 01:00:00:09\r\n\
* FROM CLIP NAME:  clip_A\r\n\
002  ZZ100_50 V     C        01:00:04:14 01:00:04:14 01:00:00:09 01:00:00:09\r\n\
002  ZZ100_51 V     D    010 01:00:08:08 01:00:08:18 01:00:00:09 01:00:00:19\r\n\
* FROM CLIP NAME:  clip_A\r\n\
* TO CLIP NAME:  clip_B\r\n";

    #[test]
    fn the_dissolve_sample() {
        let l = p(&format!("\u{feff}{DISSOLVE}"));
        assert_eq!((l.title.as_deref(), l.fcm), (Some("dissolve test"), Some(Fcm::NonDrop)));
        assert_eq!(l.entries.len(), 2);
        let (a, b) = (&l.entries[0], &l.entries[1]);
        assert_eq!(
            (a.name.as_deref(), a.start.written().as_deref(), tc(&a.end).as_str()),
            (Some("clip_A"), Some("01:00:04:05"), "01:00:04:14")
        );
        assert_eq!(a.note, None);
        assert_eq!((b.name.as_deref(), b.note), (Some("clip_B"), Some(EntryNote::Dissolve { frames: 10 })));
        assert!(
            matches!(&b.origin, Origin::EdlEvent { line: 7, event: 2, reel, clip_name: Some(n), .. } if reel == "ZZ100_51" && n == "clip_B")
        );
        assert_eq!(codes(&l), [(2, "EDL_TRANSITION_OUTGOING")]);
    }

    /// Security review 006 US3 M1: long non-ASCII tokens are reported, not a panic.
    #[test]
    fn non_ascii_tokens_are_errors_not_panics() {
        let tok = format!("a{}", "é".repeat(20));
        for col in 0..4 {
            let mut tcs = ["00:00:01:00"; 4].map(str::to_owned);
            tcs[col] = tok.clone();
            let e = errs(&format!("001 R V C {}\n", tcs.join(" ")));
            assert!(e[0].1.contains("is not timecode"), "{e:?}");
        }
    }

    #[test]
    fn too_many_events_are_refused() {
        let line = "001 AX V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n";
        let e = errs(&line.repeat(MAX_EVENTS + 1));
        assert!(e.last().unwrap().1.contains("more than 50000 events"), "{:?}", e.last());
    }

    #[test]
    fn identities_are_listed_ten_at_most() {
        let names: Vec<String> = (0..25).map(|i| format!("s{i}")).collect();
        let l = list(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let shown = list_identities(&l);
        assert!(shown.ends_with("\"s9\" and 15 more"), "{shown}");
    }

    #[test]
    fn file_names_as_clip_names_lose_their_extension() {
        for (clip, want) in [
            ("A001C003.mov", "A001C003"),
            ("C:\\m\\b.MXF", "b"),
            ("Shot 1.2", "Shot 1.2"),
            ("v1.final", "v1.final"),
            ("x.264", "x.264"),
            ("Dr.Who", "Dr.Who"),
            ("take.1", "take.1"),
            ("Intro", "Intro"),
            ("..", "clip"),
            (".", "clip"),
        ] {
            assert_eq!(output_name(clip), want, "{clip}");
        }
    }
    /// Senior review 006 US3 M1: a reverse retime (out before in) with an M2 line is skipped;
    /// without one it is an error with its line.
    #[test]
    fn reversed_events_need_their_m2_line() {
        let l = p("001 AX V C 00:00:05:00 00:00:03:00 00:00:00:00 00:00:02:00\nM2 AX -025.0 00:00:05:00\n\
                   002 AX V C 00:00:06:00 00:00:07:00 00:00:02:00 00:00:03:00\n");
        assert_eq!(codes(&l), [(1, "EDL_SPEED_CHANGE")]);
        assert_eq!(l.entries.len(), 1);
        let e = errs("001 AX V C 00:00:05:00 00:00:03:00 00:00:00:00 00:00:02:00\n");
        assert!(e[0].0 == 1 && e[0].1.contains("before the source in"), "{e:?}");
    }

    /// Senior review 006 US3 M2: fades from black and per-line FROM comments.
    #[test]
    fn transition_names_from_black_and_per_line() {
        let l = p("001 BL V C 00:00:00:00 00:00:00:00 01:00:00:00 01:00:00:00\n\
                   001 AX V D 030 01:00:10:00 01:00:15:00 01:00:00:00 01:00:05:00\n* FROM CLIP NAME: X.mov\n");
        assert_eq!(codes(&l), [(1, "EDL_GENERATOR")]);
        assert_eq!(
            (l.entries[0].name.as_deref(), l.entries[0].identity.as_deref()),
            (Some("X"), Some("X.mov"))
        );
        let l = p("002 AX V C 01:00:04:14 01:00:04:14 01:00:00:09 01:00:00:09\n* FROM CLIP NAME: A.mov\n\
                   002 AX V D 010 01:00:08:08 01:00:08:18 01:00:00:09 01:00:00:19\n* FROM CLIP NAME: B.mov\n");
        assert_eq!(l.entries[0].identity.as_deref(), Some("B.mov"));
    }

    /// Senior review 006 US3 M4, L2, L5: with no FCM line `;` decides; `;` under NON-DROP is a
    /// note; an unreadable M2 is a note; `C 000` is accepted.
    #[test]
    fn separators_m2_notes_and_cut_lengths() {
        let l = p("001 AX V C 00:01:00;02 00:01:01;00 00:00:00:00 00:00:01:00\n");
        assert!(matches!(&l.entries[0].start, TimeRef::Timecode(t) if t.drop));
        let l = p(
            "FCM: NON-DROP FRAME\n001 AX V C 000 00:01:00;02 00:01:01;00 00:00:00:00 00:00:01:00\nm2 AX abc 00:01:00:02\n",
        );
        assert!(matches!(&l.entries[0].start, TimeRef::Timecode(t) if !t.drop));
        assert_eq!(l.notes.len(), 2, "{:?}", l.notes);
    }

    #[test]
    fn eight_and_nine_field_lines_and_wipes() {
        let l = p("001 AX V C 00:00:01:00 00:00:02:00 01:00:00:00 01:00:01:00\n\
                   002 AX V C 00:00:02:00 00:00:02:00 01:00:01:00 01:00:01:00\n\
                   002 AX V W012 020 00:00:05:00 00:00:06:00 01:00:01:00 01:00:02:00\n\
                   003 AX V D 005 00:00:07:00 00:00:08:00 01:00:02:00 01:00:03:00\n");
        let notes: Vec<_> = l.entries.iter().map(|e| e.note).collect();
        assert_eq!(
            notes,
            [None, Some(EntryNote::Wipe { frames: 20 }), Some(EntryNote::Dissolve { frames: 5 })]
        );
        assert_eq!(l.entries[0].name.as_deref(), Some("event 001"));
        assert_eq!(codes(&l), [(2, "EDL_TRANSITION_OUTGOING")]);
    }

    #[test]
    fn fcm_changes_mid_file_and_the_separator_is_ignored() {
        let l = p("FCM: NON-DROP FRAME\n001 AX V C 00:00:01;00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                   FCM: DROP FRAME\n002 AX V C 00:01:00:02 00:01:01.00 00:00:00:00 00:00:01:00\n");
        assert_eq!(l.fcm, Some(Fcm::NonDrop));
        let drops: Vec<_> =
            l.entries.iter().map(|e| matches!(&e.start, TimeRef::Timecode(t) if t.drop)).collect();
        assert_eq!(drops, [false, true]);
        assert_eq!(l.entries[1].start.written().as_deref(), Some("00:01:00;02"));
    }

    #[test]
    fn one_case_per_skip_code() {
        let l = p("001 AX A C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                   002 AX AA C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                   003 BL V C 00:00:00:00 00:00:01:00 00:00:00:00 00:00:01:00\n\
                   004 AX V K B 000 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                   005 AX V KO 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                   006 AX V C 00:00:03:00 00:00:03:00 00:00:00:00 00:00:00:00\n\
                   007 AX A/V C 00:00:04:00 00:00:05:00 00:00:00:00 00:00:01:00\n\
                   008 AX V C 00:00:06:00 00:00:07:00 00:00:00:00 00:00:01:00\n\
                   M2   AX       050.0                00:00:06:00\n");
        assert_eq!(
            codes(&l),
            [
                (1, "EDL_AUDIO_ONLY"),
                (2, "EDL_AUDIO_ONLY"),
                (3, "EDL_GENERATOR"),
                (4, "EDL_KEY"),
                (5, "EDL_KEY"),
                (6, "EDL_ZERO_LENGTH")
            ]
        );
        assert_eq!(l.entries.len(), 2, "A/V is video");
        assert_eq!(
            l.entries[1].speed.as_deref(),
            Some("050.0"),
            "speed is checked against the video's rate when planned"
        );
    }

    #[test]
    fn comments_attach_to_their_event_and_name_the_source() {
        let l = p("001 AX V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                   * FROM CLIP NAME: \u{1b}[2JInterview\n* SOURCE FILE: C:\\media\\a001.mov\n\
                   002 R2 V C 00:00:03:00 00:00:04:00 00:00:00:00 00:00:01:00\n\
                   * FROM FILE: /m/b.mxf\n\
                   003 R3 V C 00:00:05:00 00:00:06:00 00:00:00:00 00:00:01:00\n");
        let got: Vec<_> = l.entries.iter().map(|e| (e.name.as_deref(), e.identity.as_deref())).collect();
        assert_eq!(
            got,
            [
                (Some("Interview"), Some("Interview")),
                (Some("event 002"), Some("/m/b.mxf")),
                (Some("event 003"), Some("R3"))
            ]
        );
    }

    #[test]
    fn every_bad_line_is_reported_in_one_pass() {
        let e = errs(
            "001 AX V C 00:00:01:00 00:00:02:00 00:00:00:00\n\
                      002 AX V C 00:00:01:00 00:00:02:00 00:00:00:00 0x:00:01:00\n\
                      003 AX V Q 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                      004 AX V D 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                      005 AX V C 00:00:03:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                      99999999999999999999 AX V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                      007 AX V D 4294967296 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                      008 AX V C 00:61:00:00 00:00:02:00 00:00:00:00 00:00:01:00\n\
                      FCM: SOMETHING\n",
        );
        let lines: Vec<_> = e.iter().map(|(l, _)| *l).collect();
        assert_eq!(lines, [1, 2, 3, 4, 5, 6, 7, 8, 9], "{e:#?}");
        assert!(e[5].1.contains("larger than"), "{}", e[5].1);
        assert!(e[6].1.contains("larger than"), "{}", e[6].1);
    }

    #[test]
    fn not_utf8_too_big_and_empty_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("x.edl");
        std::fs::write(&f, b"001 AX V C \xff\n").unwrap();
        assert!(load(&f).unwrap_err()[0].message.contains("not UTF-8"));
        std::fs::write(&f, vec![b' '; (crate::input::MAX_INPUT_BYTES + 1) as usize]).unwrap();
        assert!(load(&f).unwrap_err()[0].message.contains("16 MiB"));
        assert!(errs("TITLE: nothing\n")[0].1.contains("no events"));
    }

    #[test]
    fn a_thousand_events_parse_quickly() {
        let mut text = String::from("TITLE: big\nFCM: NON-DROP FRAME\n");
        for i in 1..=1000u32 {
            let (s, m) = (i % 60, (i / 60) % 60);
            text.push_str(&format!("{i:04} AX V C 00:{m:02}:{s:02}:00 00:{m:02}:{s:02}:10 01:00:00:00 01:00:00:10\n* FROM CLIP NAME: c{i}\n"));
        }
        let t = std::time::Instant::now();
        let l = p(&text);
        assert_eq!(l.entries.len(), 1000);
        // About 20 ms in a debug build; the bound allows for a loaded CI runner.
        assert!(t.elapsed() < std::time::Duration::from_secs(1), "{:?}", t.elapsed());
    }

    fn list(ids: &[&str]) -> CutList {
        let mut text = String::new();
        for (i, id) in ids.iter().enumerate() {
            text.push_str(&format!("{:03} AX V C 00:00:{i:02}:00 00:00:{i:02}:10 00:00:00:00 00:00:00:10\n* FROM CLIP NAME: {id}\n", i + 1));
        }
        p(&text)
    }
    fn kept(s: &Selection) -> Vec<&str> {
        s.kept.iter().map(|e| e.identity.as_deref().unwrap()).collect()
    }

    #[test]
    fn one_identity_with_one_input_keeps_everything() {
        let l = p(
            "001 AX V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n002 AX V C 00:00:03:00 00:00:04:00 00:00:00:00 00:00:01:00\n",
        );
        let s = select_events(&l, Path::new("/v/whatever.mp4"), 1, None).unwrap();
        assert_eq!((s.kept.len(), s.skipped.len(), s.unmatched_single), (2, 0, None));
    }

    #[test]
    fn one_identity_with_several_inputs_goes_to_the_matching_one() {
        let l = list(&["A001.mov", "A001.mov"]);
        let s = select_events(&l, Path::new("/v/a001.MP4"), 2, None).unwrap();
        assert_eq!(s.kept.len(), 2, "stems match, case and extension aside");
        let s = select_events(&l, Path::new("/v/b.mp4"), 2, None).unwrap();
        assert_eq!((s.kept.len(), s.skipped.len(), s.unmatched_single.as_deref()), (0, 2, Some("A001.mov")));
        assert!(s.skipped.iter().all(|k| k.code == SkipCode::EdlOtherSource));
    }

    #[test]
    fn several_identities_keep_the_videos_own() {
        let l = list(&["interview", "broll.mov", "interview"]);
        let s = select_events(&l, Path::new("/v/Interview.mp4"), 1, None).unwrap();
        assert_eq!(kept(&s), ["interview", "interview"]);
        assert_eq!(s.skipped.len(), 1);
        let s = select_events(&l, Path::new("/v/BROLL.mov"), 1, None).unwrap();
        assert_eq!(kept(&s), ["broll.mov"]);
        let e = select_events(&l, Path::new("/v/other.mp4"), 1, None).unwrap_err();
        assert!(e.contains("\"interview\", \"broll.mov\"") && e.contains("--edl-source"), "{e}");
    }

    #[test]
    fn edl_source_picks_one() {
        let l = list(&["interview", "broll.mov"]);
        let s = select_events(&l, Path::new("/v/x.mp4"), 1, Some("BROLL")).unwrap();
        assert_eq!(kept(&s), ["broll.mov"]);
        let e = select_events(&l, Path::new("/v/x.mp4"), 1, Some("nope")).unwrap_err();
        assert!(e.contains("matches no event"), "{e}");
    }

    #[test]
    fn identity_order_is_clip_name_then_file_then_reel() {
        let l = p(
            "001 R1 V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n* FROM FILE: /m/file1.mov\n* FROM CLIP NAME: named\n\
                   002 R2 V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n* FROM FILE: D:\\m\\file2.mov\n\
                   003 R3 V C 00:00:01:00 00:00:02:00 00:00:00:00 00:00:01:00\n",
        );
        for (video, want) in [("named.mp4", "named"), ("file2.mxf", "D:\\m\\file2.mov"), ("r3.mov", "R3")] {
            let s = select_events(&l, &PathBuf::from("/v").join(video), 1, None).unwrap();
            assert_eq!(kept(&s), [want], "{video}");
        }
    }
}
