//! Expanding chapters and cut lists into explicit, editable clips (research R10, desktop
//! imports). The request is planned exactly as `rmedia clip --dry-run` plans it, and each
//! planned job becomes a clip with clock times, its name and its `from` origin, so the desktop
//! and the CLI give the same clips (SC-006).

use crate::error::IssueCode;
use crate::plan::{self, Caps, Issue, Severity};
use crate::request::{
    BatchRequest, ClipFrom, ClipRequest, CutSource, OnExists, Options, PartialOptions, StartTimecode,
};
use crate::time::{EndRef, TimeRef};
use crate::tools::Tools;
use tokio_util::sync::CancellationToken;

use super::CutListReport;

/// What [`expand`] gives: the request with every source as explicit clips, what each chapters
/// or cut-list source skipped and why, and the warnings (YouTube's rules, sources without
/// chapters).
#[derive(Debug, Clone)]
pub struct Expanded {
    pub request: BatchRequest,
    pub reports: Vec<CutListReport>,
    pub warnings: Vec<Issue>,
}

/// Expands every `Chapters` and `List` source of `req` into explicit clips. Sources that are
/// already clips are kept as they are. Times are the clock times the planner resolved (exact,
/// never snapped to keyframes); each clip's `from` is the chapter, EDL event or list line it
/// came from, with its transition. Planning errors (a list for another video, an event past the
/// end) are returned as they are, as the CLI would refuse them.
pub async fn expand(
    req: &BatchRequest,
    tools: &Tools,
    caps: &Caps,
    cancel: &CancellationToken,
) -> Result<Expanded, Vec<Issue>> {
    // Only the sources to expand are planned (explicit clips stay as written, unprobed), for
    // times only: no upscale, GIF or fit (a fit may trim). The sources' own options are kept on
    // the result rather than planned with.
    let expanding: Vec<usize> =
        (0..req.sources.len()).filter(|&i| !matches!(req.sources[i].cuts, CutSource::Clips(_))).collect();
    if expanding.is_empty() {
        return Ok(Expanded { request: req.clone(), reports: Vec::new(), warnings: Vec::new() });
    }
    // Names don't matter here (the clips keep theirs, not the output paths), so outputs that
    // exist or collide are renamed rather than refusing the import.
    let probe_req = BatchRequest {
        defaults: Options { on_exists: OnExists::Rename, ..Options::default() },
        sources: expanding
            .iter()
            .map(|&i| crate::request::SourceRequest {
                overrides: PartialOptions::default(),
                ..req.sources[i].clone()
            })
            .collect(),
    };
    let planned = plan::plan(&probe_req, tools, caps, cancel).await;
    if planned.cancelled {
        return Err(vec![Issue {
            severity: Severity::Error,
            code: IssueCode::Cancelled,
            origin: crate::request::Origin::Gui,
            message: "cancelled".into(),
            detail: None,
        }]);
    }
    // Explicit clips elsewhere in the request mean a video without chapters is only skipped,
    // as when the CLI plans it all (research R6).
    let has_clips = req.sources.iter().any(|s| !s.clips().is_empty());
    let mut issues = planned.issues;
    for i in issues.iter_mut().filter(|i| has_clips && i.code == IssueCode::NoChapters) {
        i.severity = Severity::Warning;
    }
    // Free space is the run's concern, not the import's.
    let (errors, warnings): (Vec<Issue>, Vec<Issue>) = issues
        .into_iter()
        .filter(|i| i.code != IssueCode::DiskFull)
        .partition(|i| i.severity == Severity::Error);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut request = req.clone();
    for (planned_index, &i) in expanding.iter().enumerate() {
        let clips = planned
            .jobs
            .iter()
            .filter(|j| j.source_index == planned_index)
            .map(|j| ClipRequest {
                start: TimeRef::Clock(j.requested.start),
                end: EndRef::At(TimeRef::Clock(j.requested.end)),
                name: j.name.clone(),
                overrides: PartialOptions::default(),
                origin: j.origin.clone(),
                from: Some(ClipFrom { origin: j.origin.clone(), transition: j.transition }),
            })
            .collect();
        request.sources[i].cuts = CutSource::Clips(clips);
    }
    Ok(Expanded { request, reports: planned.cut_lists, warnings })
}

/// A chapter as the desktop lists it: user time, seconds; the title made safe to show.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ChapterRow {
    pub number: u32,
    pub start: f64,
    pub end: f64,
    #[cfg_attr(feature = "ts", ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// The video's chapters in user time (empty when it has none).
pub fn chapter_rows(media: &crate::probe::MediaInfo) -> Vec<ChapterRow> {
    let zero = media.zero_point();
    media
        .chapters
        .iter()
        .map(|c| ChapterRow {
            number: c.number,
            start: c.start.saturating_sub(zero).as_secs_f64(),
            end: c.end.saturating_sub(zero).as_secs_f64(),
            title: c.title.as_deref().map(|t| super::display_safe(t).into_owned()),
        })
        .collect()
}

/// A time field resolved against its source (contracts/tauri-commands.md › `resolve_time`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ResolvedField {
    /// The position in seconds; for a length (`+…`), the length.
    pub seconds: f64,
    /// The 0-based frame, when the text named one (timecode, `Nf`).
    #[cfg_attr(feature = "ts", ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<u64>,
    /// The text as written, when it was timecode or a frame number.
    #[cfg_attr(feature = "ts", ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
    /// An end field's `+length`.
    pub length: bool,
    /// An end field's `end`: `seconds` is the video's duration.
    pub to_end: bool,
}

/// Resolves a start (`end = false`) or end field's text against the probed source: clock
/// times as they are, timecode and frame numbers by the source's rate and start timecode, as
/// the planner does (research R1–R3); `start_timecode` is the video's override, if any. VFR frame numbers read the frame times they need.
pub async fn resolve_field(
    tools: &Tools,
    media: &crate::probe::MediaInfo,
    text: &str,
    end: bool,
    start_timecode: Option<&StartTimecode>,
    cancel: &CancellationToken,
) -> Result<ResolvedField, String> {
    use super::timebase::{ResolvedTime, TimeBase};
    let field = |seconds: f64, frame, written, length, to_end| ResolvedField {
        seconds,
        frame,
        written,
        length,
        to_end,
    };
    let (r, length) = if end {
        match EndRef::parse(text).map_err(|e| e.to_string())? {
            EndRef::EndOfMedia => {
                let d = media.duration.ok_or("the video's duration is unknown")?;
                return Ok(field(d.as_secs_f64(), None, None, false, true));
            }
            EndRef::At(r) => (r, false),
            EndRef::Duration(r) => (r, true),
        }
    } else {
        (TimeRef::parse(text).map_err(|e| e.to_string())?, false)
    };
    if let TimeRef::Clock(t) = r {
        return Ok(field(t.as_secs_f64(), None, None, length, false));
    }
    let tb = TimeBase::from_probe(media, start_timecode);
    let times = match (&r, tb.vfr) {
        (TimeRef::Frame(n), true) => Some(
            crate::smart::keyframes::frame_times_until(tools, media, *n, cancel)
                .await
                .map_err(|e| e.to_string())?,
        ),
        _ => None,
    };
    let at = if length {
        let zero = ResolvedTime { at: crate::time::Ts::ZERO, frame: Some(0), written: None };
        tb.resolve_length(&r, &zero, times.as_deref()).map_err(|e| e.0)?
    } else {
        tb.resolve(&r, times.as_deref()).map_err(|e| e.0)?
    };
    let written = if length { r.written().map(|w| format!("+{w}")) } else { at.written };
    Ok(field(at.at.as_secs_f64(), at.frame, written, length, false))
}
