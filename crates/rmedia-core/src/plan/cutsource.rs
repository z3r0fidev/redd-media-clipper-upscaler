//! Expanding a source's cuts (clips, chapters or a cut list) into resolved clips before
//! `plan_clip` (research R10).

use crate::request::ClipRequest;
use crate::time::{EndRef, EndSpec, Ts};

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
