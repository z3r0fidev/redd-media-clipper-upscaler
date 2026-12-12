//! Expanding a source's cuts (clips, chapters or a cut list) into resolved clips before
//! `plan_clip` (research R10).

use super::*;
use crate::cutlist::chapters::{self, ChapterSelect};
use crate::cutlist::timebase::{ResolveError, TimeBase};
use crate::cutlist::{CutEntry, CutList, CutListKind, CutListReport, EntryEnd, SkippedEntry, edl};
use crate::error::SkipCode;
use crate::request::{CutSource, Options, PartialOptions};
use crate::time::{EndRef, TimeRef};

impl Planner<'_> {
    /// Plans every clip of one probed source: its explicit clips now; chapters and cut lists
    /// (expanded from the probe) as each user story lands.
    pub(super) async fn plan_cuts(&mut self, source: &SourceRequest, media: &MediaInfo, base: &Options) {
        match &source.cuts {
            CutSource::Clips(clips) => {
                // Timecode and frame numbers resolve against the source; clock-time clips skip
                // this, so their plans are unchanged (FR-005).
                let timebase = clips
                    .iter()
                    .any(|c| clock(c).is_none())
                    .then(|| TimeBase::from_probe(media, source.start_timecode.as_ref()));
                let times = match &timebase {
                    Some(tb) => match self.frame_times(source, media, tb, clips).await {
                        Ok(t) => t,
                        Err(()) => return,
                    },
                    None => None,
                };
                for (i, clip) in clips.iter().enumerate() {
                    if self.cancel.is_cancelled() {
                        return;
                    }
                    let at = match (clock(clip), &timebase) {
                        (Some(at), _) => at,
                        (None, Some(tb)) => match resolve_clip(tb, clip, times.as_deref()) {
                            Ok(at) => at,
                            Err(e) => {
                                self.error(&clip.origin, IssueCode::InvalidInput, e.0);
                                continue;
                            }
                        },
                        (None, None) => unreachable!("a time base is built when a clip needs one"),
                    };
                    let opts = clip.overrides.apply(base);
                    self.plan_clip(source, media, i + 1, clip, at, &opts).await;
                }
            }
            CutSource::Chapters { select } => self.plan_chapters(source, media, base, select).await,
            CutSource::List(list) => self.plan_list(source, media, base, list).await,
        }
    }

    /// One clip per kept event of an EDL (research R4). The events for this video are picked
    /// first; a drop-frame EDL on a video without drop-frame, and an EDL whose every event falls
    /// outside the video, are refused once for the source.
    async fn plan_list(&mut self, source: &SourceRequest, media: &MediaInfo, base: &Options, list: &CutList) {
        let is_edl = list.kind == CutListKind::Edl;
        // A list's warnings (YouTube's rules) are about the file: shown once, however many
        // inputs it cuts.
        let first_use = self.lists_warned.insert(list.file.clone());
        if first_use {
            for (origin, message) in &list.warnings {
                self.issues.push(Issue {
                    severity: Severity::Warning,
                    code: IssueCode::InvalidInput,
                    origin: origin.clone(),
                    message: message.clone(),
                    detail: None,
                });
            }
        }
        // Only an EDL names its sources; other lists cut every input (research R4).
        let selection = if is_edl {
            let inputs = self.list_users.get(&list.file).copied().unwrap_or(1);
            let selection = match edl::select_events(list, &source.path, inputs, list.edl_source.as_deref()) {
                Ok(s) => s,
                Err(msg) => return self.error(&source.origin, IssueCode::InvalidInput, msg),
            };
            match &selection.unmatched_single {
                Some(id) => {
                    self.edl_unmatched
                        .entry(list.file.clone())
                        .or_insert_with(|| (id.clone(), source.origin.clone()));
                }
                None => {
                    self.edl_matched.insert(list.file.clone());
                }
            }
            selection
        } else {
            edl::Selection { kept: list.entries.clone(), ..Default::default() }
        };
        let tb = TimeBase::from_probe(media, source.start_timecode.as_ref());
        let is_drop = |e: &CutEntry| matches!(&e.start, TimeRef::Timecode(t) if t.drop);
        if selection.kept.iter().any(is_drop) && !tb.drop_allowed {
            let rate = tb.rate.map(|(n, d)| format!("{:.3} fps", f64::from(n) / f64::from(d)));
            return self.error(
                &source.origin,
                IssueCode::InvalidInput,
                format!(
                    "{} is drop-frame (FCM: DROP FRAME), but {} is {}: drop-frame exists only at 29.97 and 59.94 fps",
                    list.file.display(),
                    source.path.display(),
                    rate.as_deref().unwrap_or("of unknown rate")
                ),
            );
        }
        // One error per EDL, not one per event, when its FCM disagrees with the video's start
        // timecode (senior review 006 T064 M1).
        let mismatch = selection.kept.iter().find_map(|e| match &e.start {
            TimeRef::Timecode(t) => tb.edl_mismatch(t.drop),
            _ => None,
        });
        if let (Some(why), CutListKind::Edl) = (mismatch, list.kind) {
            return self.error(
                &source.origin,
                IssueCode::InvalidInput,
                format!("{} {why}", list.file.display()),
            );
        }
        let mut skipped = list.skipped.clone();
        skipped.extend(selection.skipped);
        // The file's own notes (ignored tag columns), like its warnings, once (senior review
        // 006 US4 L4).
        let mut notes = if first_use { list.notes.clone() } else { Vec::new() };
        // Frames beyond the video's rate are refused per event; frames that stay well under it
        // suggest a timeline at another rate (23.976 conformed to 24p, research R4).
        if let (Some(nominal), Some(top)) = (tb.nominal, selection.kept.iter().filter_map(max_frames).max())
            && is_edl
            && selection.kept.len() >= 5
            && [24, 25, 30, 50, 60].contains(&(u32::from(top) + 1))
            && u32::from(top) + 1 < nominal
        {
            notes.push(format!(
                "the EDL's frames go up to {top}, as at {} fps; the video counts {nominal} frames a second",
                top + 1
            ));
        }
        let fps = tb.rate.map(|(n, d)| f64::from(n) / f64::from(d));
        let mut clips = Vec::new();
        for e in selection.kept {
            let speed = e.speed.as_deref().and_then(|s| s.parse::<f64>().ok());
            // 0.2% covers the NTSC rates written rounded (`030.0` at 29.97, senior review L1).
            if let (Some(speed), Some(fps)) = (speed, fps)
                && (speed - fps).abs() > (fps * 0.002).max(0.01)
            {
                skipped.push(SkippedEntry::new(e.origin.clone(), SkipCode::EdlSpeedChange));
                continue;
            }
            let end = match e.end {
                EntryEnd::At(r) => EndRef::At(r),
                EntryEnd::Duration(r) => EndRef::Duration(r),
                EntryEnd::NextStart | EntryEnd::EndOfMedia => EndRef::EndOfMedia,
            };
            let clip = ClipRequest {
                start: e.start,
                end,
                name: e.name,
                overrides: PartialOptions::default(),
                origin: e.origin,
                from: None,
            };
            let before = tb.before_start(&clip.start);
            clips.push((resolve_clip(&tb, &clip, None), clip, e.note, before));
        }
        // Every event before the start or after the end: most likely the wrong start timecode.
        let duration = media.duration.unwrap_or(Ts::from_micros(i64::MAX));
        let outside = |(r, _, _, before): &(Result<ClockClip, ResolveError>, ClipRequest, _, bool)| {
            *before || r.as_ref().is_ok_and(|at| at.start >= duration)
        };
        if is_edl && !clips.is_empty() && clips.iter().all(outside) {
            let start = tb.start_written().unwrap_or_else(|| "00:00:00:00".into());
            return self.error(
                &source.origin,
                IssueCode::InvalidInput,
                format!(
                    "every event of {} falls outside {} (start timecode {start}); if the editor gave the \
                     video another start timecode, set it with --start-timecode",
                    list.file.display(),
                    source.path.display()
                ),
            );
        }
        let before = self.jobs.len();
        for (i, (resolved, clip, note, _)) in clips.into_iter().enumerate() {
            if self.cancel.is_cancelled() {
                return;
            }
            match resolved {
                Ok(mut at) => {
                    at.transition = note;
                    self.plan_clip(source, media, i + 1, &clip, at, base).await;
                }
                Err(e) => self.error(&clip.origin, IssueCode::InvalidInput, e.0),
            }
        }
        self.cut_lists.push(CutListReport {
            source: source.path.clone(),
            kind: list.kind.as_str().into(),
            file: Some(list.file.clone()),
            title: list.title.clone(),
            fcm: list.fcm,
            start_timecode: tb.start_written(),
            frame_rate: tb.rate.map(|(n, d)| format!("{n}/{d}")),
            vfr: tb.vfr,
            clips: self.jobs.len() - before,
            skipped,
            notes,
        });
    }

    /// One clip per selected chapter (research R6). A video without chapters is a
    /// `NO_CHAPTERS` warning here; `plan_with_targets` makes it an error when nothing at all
    /// was planned.
    async fn plan_chapters(
        &mut self,
        source: &SourceRequest,
        media: &MediaInfo,
        base: &Options,
        select: &ChapterSelect,
    ) {
        if media.chapters.is_empty() {
            self.issues.push(Issue {
                severity: Severity::Warning,
                code: IssueCode::NoChapters,
                origin: source.origin.clone(),
                message: format!("{} has no chapters; skipped", source.path.display()),
                detail: None,
            });
            return;
        }
        let expanded = match chapters::expand(&media.chapters, media.zero_point(), select) {
            Ok(x) => x,
            Err(msg) => return self.error(&source.origin, IssueCode::InvalidInput, msg),
        };
        if expanded.clips.is_empty() {
            // Every selected chapter is empty: as good as none (review 006 M2).
            self.issues.push(Issue {
                severity: Severity::Warning,
                code: IssueCode::NoChapters,
                origin: source.origin.clone(),
                message: format!("{} has no chapters with a length; skipped", source.path.display()),
                detail: None,
            });
        }
        let before = self.jobs.len();
        for c in &expanded.clips {
            if self.cancel.is_cancelled() {
                return;
            }
            let clip = ClipRequest {
                start: c.start.into(),
                end: EndRef::At(c.end.into()),
                name: Some(c.name.clone()),
                overrides: PartialOptions::default(),
                origin: c.origin.clone(),
                from: None,
            };
            let at = ClockClip {
                start: c.start,
                end: EndSpec::At(c.end),
                written: None,
                frames: None,
                transition: None,
            };
            self.plan_clip(source, media, c.index, &clip, at, base).await;
        }
        self.cut_lists.push(CutListReport {
            source: source.path.clone(),
            kind: "chapters".into(),
            file: None,
            title: None,
            fcm: None,
            start_timecode: None,
            frame_rate: None,
            vfr: false,
            clips: self.jobs.len() - before,
            skipped: expanded.skipped,
            notes: Vec::new(),
        });
    }
}

/// The highest frames field of an entry's timecodes.
fn max_frames(e: &CutEntry) -> Option<u16> {
    let f = |r: &TimeRef| match r {
        TimeRef::Timecode(t) => Some(t.frames),
        _ => None,
    };
    let end = match &e.end {
        EntryEnd::At(r) => f(r),
        _ => None,
    };
    f(&e.start).max(end)
}

/// A clip's start and end as clock times, the form `plan_clip` cuts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ClockClip {
    pub start: Ts,
    pub end: EndSpec,
    /// The start and end as written, when either was timecode or a frame number.
    pub written: Option<WrittenTimes>,
    pub frames: Option<FrameNumbers>,
    /// An EDL dissolve or wipe this clip is the incoming side of (feature 006).
    pub transition: Option<crate::cutlist::EntryNote>,
}

/// The clip's times when both are clock times (or `end`); `None` when either needs the source.
pub(super) fn clock(clip: &ClipRequest) -> Option<ClockClip> {
    let start = clip.start.as_clock()?;
    let end = match &clip.end {
        EndRef::At(t) => EndSpec::At(t.as_clock()?),
        EndRef::Duration(t) => EndSpec::Duration(t.as_clock()?),
        EndRef::EndOfMedia => EndSpec::EndOfMedia,
    };
    Some(ClockClip { start, end, written: None, frames: None, transition: None })
}

/// Resolves a clip whose start or end is timecode or a frame number (research R1–R3).
pub(super) fn resolve_clip(
    tb: &TimeBase,
    clip: &ClipRequest,
    times: Option<&[Ts]>,
) -> Result<ClockClip, ResolveError> {
    let start = tb.resolve(&clip.start, times)?;
    let (end, last) = match &clip.end {
        EndRef::At(r) => {
            let e = tb.resolve(r, times)?;
            (EndSpec::At(e.at), Some(e))
        }
        // A clock-time length stays a length, as before 006.
        EndRef::Duration(TimeRef::Clock(d)) => (EndSpec::Duration(*d), None),
        EndRef::Duration(r) => {
            let e = tb.resolve_length(r, &start, times)?;
            (EndSpec::At(e.at), Some(e))
        }
        EndRef::EndOfMedia => (EndSpec::EndOfMedia, None),
    };
    let end_written = last.as_ref().and_then(|e| e.written.clone());
    let end_frame = last.as_ref().and_then(|e| e.frame);
    let refs = start.written.is_some() || end_written.is_some();
    Ok(ClockClip {
        start: start.at,
        end,
        written: refs.then(|| WrittenTimes { start: start.written.clone(), end: end_written }),
        frames: refs.then_some(FrameNumbers { start: start.frame, end: end_frame }),
        transition: None,
    })
}

/// The highest frame a source's clips need the time of, when the source is VFR and any clip
/// counts frames (`Nf`); `None` when no frame times are needed. With the times read so far
/// (`times`), a start that isn't a frame number is placed among them; without, it is estimated
/// from the average rate with room to spare, and [`Planner::frame_times`] reads further when
/// the estimate falls short (senior review 006 US2 M2).
fn frames_needed(tb: &TimeBase, clips: &[ClipRequest], times: Option<&[Ts]>) -> Option<u64> {
    if !tb.vfr {
        return None;
    }
    let (num, den) = tb.rate?;
    let counts_frames = |c: &ClipRequest| {
        matches!(c.start, TimeRef::Frame(_))
            || matches!(&c.end, EndRef::At(TimeRef::Frame(_)) | EndRef::Duration(TimeRef::Frame(_)))
    };
    // Where a start that isn't a frame number lands, as a frame index.
    let index_of = |r: &TimeRef| -> u64 {
        let at = tb.resolve(r, None).map(|t| t.at).unwrap_or(Ts::ZERO);
        match times {
            Some(t) => t.partition_point(|&x| x < at) as u64,
            None => {
                ((at.as_secs_f64() * f64::from(num) / f64::from(den) * 1.1).ceil() as u64).saturating_add(16)
            }
        }
    };
    clips
        .iter()
        .filter(|c| counts_frames(c))
        .flat_map(|c| {
            let start = match &c.start {
                TimeRef::Frame(n) => *n,
                other => index_of(other),
            };
            let end = match &c.end {
                EndRef::At(TimeRef::Frame(m)) => Some(*m),
                EndRef::Duration(TimeRef::Frame(n)) => Some(start.saturating_add(*n)),
                _ => None,
            };
            [Some(start), end]
        })
        .flatten()
        .max()
}

impl Planner<'_> {
    /// The real frame times of a VFR source, read only as far as its clips' frame numbers need
    /// (research R3). `Err(())` when reading failed or was cancelled (already reported).
    async fn frame_times(
        &mut self,
        source: &SourceRequest,
        media: &MediaInfo,
        tb: &TimeBase,
        clips: &[ClipRequest],
    ) -> Result<Option<Vec<Ts>>, ()> {
        let Some(mut n) = frames_needed(tb, clips, None) else {
            return Ok(None);
        };
        loop {
            match crate::smart::keyframes::frame_times_until(self.tools, media, n, self.cancel).await {
                Ok(t) => {
                    // Fewer than asked: the whole video was read. Otherwise check the estimate.
                    let at_end = (t.len() as u64) <= n;
                    match frames_needed(tb, clips, Some(&t)) {
                        Some(need) if !at_end && need >= t.len() as u64 => n = need.max(n.saturating_mul(2)),
                        _ => return Ok(Some(t)),
                    }
                }
                Err(crate::error::Error::Cancelled) => return Err(()),
                Err(crate::error::Error::InvalidInput(m)) => {
                    self.error(&source.origin, IssueCode::InvalidInput, m);
                    return Err(());
                }
                Err(e) => {
                    self.error(
                        &source.origin,
                        IssueCode::ProbeFailed,
                        format!("reading the frame times: {e}"),
                    );
                    return Err(());
                }
            }
        }
    }
}
