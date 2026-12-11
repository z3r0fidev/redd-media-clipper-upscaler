//! Expanding a source's cuts (clips, chapters or a cut list) into resolved clips before
//! `plan_clip` (research R10).

use super::*;
use crate::cutlist::CutListReport;
use crate::cutlist::chapters::{self, ChapterSelect};
use crate::request::{CutSource, Options, PartialOptions};
use crate::time::EndRef;

impl Planner<'_> {
    /// Plans every clip of one probed source: its explicit clips now; chapters and cut lists
    /// (expanded from the probe) as each user story lands.
    pub(super) async fn plan_cuts(&mut self, source: &SourceRequest, media: &MediaInfo, base: &Options) {
        match &source.cuts {
            CutSource::Clips(clips) => {
                for (i, clip) in clips.iter().enumerate() {
                    if self.cancel.is_cancelled() {
                        return;
                    }
                    let Some(at) = clock(clip) else {
                        self.error(
                            &clip.origin,
                            IssueCode::InvalidInput,
                            "timecode and frame numbers are not supported yet",
                        );
                        continue;
                    };
                    let opts = clip.overrides.apply(base);
                    self.plan_clip(source, media, i + 1, clip, at, &opts).await;
                }
            }
            CutSource::Chapters { select } => self.plan_chapters(source, media, base, select).await,
        }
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
            };
            let at = ClockClip { start: c.start, end: EndSpec::At(c.end) };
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

/// A clip's start and end as clock times, the form `plan_clip` cuts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ClockClip {
    pub start: Ts,
    pub end: EndSpec,
}

/// The clip's times when both are clock times (or `end`); `None` when either needs the source.
pub(super) fn clock(clip: &ClipRequest) -> Option<ClockClip> {
    let start = clip.start.as_clock()?;
    let end = match &clip.end {
        EndRef::At(t) => EndSpec::At(t.as_clock()?),
        EndRef::Duration(t) => EndSpec::Duration(t.as_clock()?),
        EndRef::EndOfMedia => EndSpec::EndOfMedia,
    };
    Some(ClockClip { start, end })
}
