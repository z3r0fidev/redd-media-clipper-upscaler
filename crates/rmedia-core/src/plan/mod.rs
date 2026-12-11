//! Turning a `BatchRequest` into concrete, validated jobs (no files are written here).

pub mod ffargs;
pub mod naming;
pub mod streams;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::error::{Error, IssueCode};
use crate::event::{JobId, Span};
use crate::exec::commit::{scratch_path, temp_path};
use crate::preset::{Preset, PresetRegistry, VideoCodec};
use crate::probe::{self, MediaInfo};
use crate::request::CutSource;
use crate::request::{
    BatchRequest, ClipRequest, DEFAULT_NAME_TEMPLATE, GIF_CLIP_NAME_TEMPLATE, GIF_MULTI_CLIP_NAME_TEMPLATE,
    GIF_NAME_TEMPLATE, MULTI_SOURCE_NAME_TEMPLATE, Mode, OnExists, Origin, SourceRequest,
    UPSCALE_CLIP_NAME_TEMPLATE, UPSCALE_MULTI_CLIP_NAME_TEMPLATE, UPSCALE_NAME_TEMPLATE,
};
use crate::time::{EndSpec, Ts};
use crate::tools::Tools;
use crate::upscale::encode::{self, ColourTags, EncodeParams};
use crate::upscale::geometry::{self, Overflow};
use crate::upscale::graph::{GraphInput, Track};
use crate::upscale::reframe;
use crate::upscale::tier::{Tier, TierDecision};
use crate::upscale::{AnalysisState, HdrMode, Reframe, UpscaleOptions, UpscalePlan, UpscaleSpec, estimate};
use ffargs::ClipSpec;
use streams::Container;

mod cutsource;
mod model;
mod planner;

pub use model::*;
use planner::*;

/// Filters smart reframe needs besides the common upscale ones (research R5, R6).
pub(crate) const SMART_FILTERS: [&str; 6] = ["sendcmd", "scdet", "metadata", "split", "overlay", "crop"];

/// How far past a smart job's end its keyframe index is read (feature 004).
const INDEX_RUNOUT: Ts = Ts::from_micros(3_000_000);

/// How far before the target an approximate (coarse) input seek lands.
const COARSE_SEEK_MARGIN: Ts = Ts::from_micros(10_000_000);

/// Validates every request and resolves outputs. Reports all problems at once (FR-003).
/// Upscale presets come from the built-ins plus the user's preset folder.
pub async fn plan(req: &BatchRequest, tools: &Tools, caps: &Caps, cancel: &CancellationToken) -> Plan {
    let config = crate::settings::config_dir();
    let presets = PresetRegistry::load(config.as_deref());
    let targets = crate::gif::target::GifTargetRegistry::load(config.as_deref());
    plan_with_targets(req, tools, caps, presets, targets, cancel).await
}

/// [`plan`] with an explicit preset registry and the built-in GIF targets (tests).
pub async fn plan_with(
    req: &BatchRequest,
    tools: &Tools,
    caps: &Caps,
    presets: PresetRegistry,
    cancel: &CancellationToken,
) -> Plan {
    plan_with_targets(req, tools, caps, presets, crate::gif::target::GifTargetRegistry::builtin(), cancel)
        .await
}

/// [`plan`] with explicit preset and GIF target registries.
pub async fn plan_with_targets(
    req: &BatchRequest,
    tools: &Tools,
    caps: &Caps,
    presets: PresetRegistry,
    targets: crate::gif::target::GifTargetRegistry,
    cancel: &CancellationToken,
) -> Plan {
    let mut planner = Planner {
        tools,
        caps,
        cancel,
        run_id: new_run_id(),
        jobs: Vec::new(),
        issues: Vec::new(),
        cut_lists: Vec::new(),
        list_users: HashMap::new(),
        edl_unmatched: HashMap::new(),
        edl_matched: HashSet::new(),
        lists_warned: HashSet::new(),
        claimed: HashSet::new(),
        sources: HashSet::new(),
        probes: HashMap::new(),
        presets,
        targets,
        source_index: 0,
    };
    for s in &req.sources {
        if let Ok(c) = std::fs::canonicalize(&s.path) {
            planner.sources.insert(path_key(&c));
        }
    }
    for s in &req.sources {
        if let CutSource::List(l) = &s.cuts {
            *planner.list_users.entry(l.file.clone()).or_default() += 1;
        }
    }
    for (i, source) in req.sources.iter().enumerate() {
        planner.source_index = i;
        planner.plan_source(req, source).await;
    }
    // An EDL of one source that no input matched cuts nothing: refused, naming the source.
    let mut unmatched: Vec<_> = std::mem::take(&mut planner.edl_unmatched).into_iter().collect();
    unmatched.sort_by(|a, b| a.0.cmp(&b.0));
    for (file, (id, origin)) in unmatched {
        if !planner.edl_matched.contains(&file) {
            planner.error(
                &origin,
                IssueCode::InvalidInput,
                format!(
                    "{} is for {id:?}, which matches no input; name the source to cut with --edl-source",
                    file.display()
                ),
            );
        }
    }
    planner.check_free_space();
    // Videos without chapters are skipped with a warning, unless that left nothing at all to
    // do: then they are errors (exit 5, research R6).
    if planner.jobs.is_empty() {
        for i in planner.issues.iter_mut().filter(|i| i.code == IssueCode::NoChapters) {
            i.severity = Severity::Error;
        }
    }
    Plan {
        run_id: planner.run_id,
        smart: SmartTotals::of(&planner.jobs),
        jobs: planner.jobs,
        issues: planner.issues,
        cancelled: cancel.is_cancelled(),
        cut_lists: planner.cut_lists,
    }
}

/// Normalized comparison key (case-insensitive on Windows).
use crate::discover::path_key;
