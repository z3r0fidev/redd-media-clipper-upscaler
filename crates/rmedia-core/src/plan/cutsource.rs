//! Expanding a source's cuts (clips, chapters or a cut list) into resolved clips before
//! `plan_clip` (research R10).

use super::*;
use crate::request::{CutSource, Options};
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
        }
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
