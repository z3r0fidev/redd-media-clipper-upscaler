//! T047 (006, US4): YouTube chapter text and LosslessCut CSV against real media (spec Story 4's
//! scenarios 1, 3 and 4).

mod common;

use std::path::Path;

use common::*;
use rmedia_core::cutlist::{CutList, losslesscut, youtube};
use rmedia_core::request::{BatchRequest, CutSource, Mode, Origin, PartialOptions, SourceRequest};
use rmedia_testkit::{Fixture, fixture, frame_count, require_engine};

fn request(src: &Path, list: CutList, out: &Path) -> BatchRequest {
    BatchRequest {
        defaults: opts(out, Mode::Accurate),
        sources: vec![SourceRequest {
            path: src.to_path_buf(),
            cuts: CutSource::List(list),
            start_timecode: None,
            overrides: PartialOptions::default(),
            origin: Origin::Cli,
        }],
    }
}

/// Cuts `list` from the 60 s, 25 fps fixture; returns each output's file name and frames.
async fn cut(list: CutList, out: &Path) -> Vec<(String, u64)> {
    let (tools, caps) = engine();
    let p = make_plan(&request(&fixture(Fixture::Gop50Mp4), list, out), &tools, &caps).await;
    assert!(p.issues.iter().all(|i| i.severity != rmedia_core::plan::Severity::Error), "{:?}", p.issues);
    let (summary, _) = run_plan(p.clone(), tools, &out.join(".state")).await;
    assert_eq!((summary.succeeded, summary.failed), (p.jobs.len(), 0), "{summary:?}");
    p.jobs
        .iter()
        .map(|j| (j.output.file_name().unwrap().to_string_lossy().into_owned(), frame_count(&j.output)))
        .collect()
}

fn check(got: &[(String, u64)], want: &[(&str, u64)]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for ((name, frames), (part, n)) in got.iter().zip(want) {
        assert!(name.contains(part), "{name} should hold {part}");
        assert!(frames.abs_diff(*n) <= 1, "{name}: {frames} frames, want {n} ±1");
    }
}

/// Scenario 1: each chapter ends at the next start, the last at the end of the video.
#[tokio::test(flavor = "multi_thread")]
async fn youtube_chapters_cut_to_the_next_start() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let list = youtube::parse(Path::new("/w/yt.txt"), "0:00 Intro\n0:20 - Middle\n[0:45] End\n").unwrap();
    check(&cut(list, d.path()).await, &[("Intro", 500), ("Middle", 625), ("End", 375)]);
}

/// Scenarios 3 and 4: an empty end runs to the end of the video; a label with a comma and
/// quotes is the clip's name.
#[tokio::test(flavor = "multi_thread")]
async fn losslesscut_rows_cut_with_their_labels() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let text = "Start,End,Name\n1.5,4,\"Goal, \"\"replay\"\"\"\n00:00:50.000,,Last\n";
    let list = losslesscut::parse(Path::new("/w/llc.csv"), text, false).unwrap();
    assert_eq!(list.entries[0].name.as_deref(), Some("Goal, \"replay\""));
    check(&cut(list, d.path()).await, &[("Goal", 63), ("Last", 250)]);
    let frames = losslesscut::parse(Path::new("/w/f.csv"), "Start,End,Name\n25,75,f\n", true).unwrap();
    check(&cut(frames, &d.path().join("f")).await, &[("f", 50)]);
}
