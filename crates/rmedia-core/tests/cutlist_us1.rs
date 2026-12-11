//! T013 (006, US1): cutting by chapters on real media.

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use common::*;
use rmedia_core::cutlist::chapters::ChapterSelect;
use rmedia_core::error::{IssueCode, SkipCode};
use rmedia_core::event::JobOutcome;
use rmedia_core::fit::FitOptions;
use rmedia_core::gif::GifOptions;
use rmedia_core::plan::{Plan, Severity};
use rmedia_core::probe;
use rmedia_core::request::{BatchRequest, CutSource, Mode, Options, Origin, PartialOptions, SourceRequest};
use rmedia_core::upscale::UpscaleOptions;
use rmedia_testkit::{Fixture, fixture, require_engine};
use tokio_util::sync::CancellationToken;

fn by_chapters(sources: &[&Path], defaults: Options) -> BatchRequest {
    BatchRequest {
        defaults,
        sources: sources
            .iter()
            .map(|p| SourceRequest {
                path: p.to_path_buf(),
                cuts: CutSource::Chapters { select: ChapterSelect::all() },
                start_timecode: None,
                overrides: PartialOptions::default(),
                origin: Origin::Cli,
            })
            .collect(),
    }
}

async fn plan_of(sources: &[&Path], defaults: Options) -> Plan {
    let (tools, caps) = engine();
    make_plan(&by_chapters(sources, defaults), &tools, &caps).await
}

fn names(p: &Plan) -> Vec<String> {
    p.jobs.iter().map(|j| j.output.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

/// 5 outputs, each as long as its chapter (±1 frame), with safe and unique names.
#[tokio::test(flavor = "multi_thread")]
async fn five_chapters_cut_in_accurate_mode() {
    require_engine!("libx264");
    for kind in [Fixture::Chapters5Mkv, Fixture::Chapters5Mp4] {
        let d = tempfile::tempdir().unwrap();
        let src = fixture(kind);
        let plan = plan_of(&[&src], opts(&d.path().join("out"), Mode::Accurate)).await;
        assert!(!plan.has_errors(), "{kind:?}: {:?}", plan.issues);
        let n = names(&plan);
        assert_eq!(n.len(), 5, "{n:?}");
        assert_eq!(n.iter().collect::<HashSet<_>>().len(), 5, "unique: {n:?}");
        for name in &n {
            assert!(!name.contains(['/', '\\', ':', '*', '?', '"', '\u{1b}']), "safe: {name:?}");
        }
        let (tools, _) = engine();
        let (summary, _) = run_plan(plan, tools.clone(), &d.path().join("state")).await;
        assert_eq!(summary.failed, 0, "{kind:?}: {summary:?}");
        let mut outs: Vec<PathBuf> =
            std::fs::read_dir(d.path().join("out")).unwrap().map(|e| e.unwrap().path()).collect();
        outs.sort();
        assert_eq!(outs.len(), 5);
        for o in &outs {
            let m = probe::probe(&tools, o, &CancellationToken::new()).await.unwrap();
            let got = m.duration.unwrap().as_secs_f64();
            // 25 fps: one frame is 0.04 s; audio may run a frame past the video.
            assert!((got - 2.0).abs() <= 0.045, "{}: {got}", o.display());
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicate_titles_get_distinct_names() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::ChaptersDupTitles);
    let plan = plan_of(&[&src], opts(d.path(), Mode::Fast)).await;
    let n = names(&plan);
    assert_eq!(n.len(), 3);
    assert_eq!(n.iter().collect::<HashSet<_>>().len(), 3, "{n:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_zero_length_chapter_is_skipped_with_a_code() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::ChapterZeroLen);
    let plan = plan_of(&[&src], opts(d.path(), Mode::Fast)).await;
    assert_eq!(plan.jobs.len(), 2);
    let report = &plan.cut_lists[0];
    assert_eq!((report.kind.as_str(), report.clips), ("chapters", 2));
    assert_eq!(report.skipped.len(), 1);
    assert_eq!(report.skipped[0].code, SkipCode::EmptyChapter);
}

/// M1: chapters are on the container timeline; clips start at the chapter minus the zero point.
#[tokio::test(flavor = "multi_thread")]
async fn chapters_shift_by_the_video_start() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::ChaptersOffsetMp4);
    let (tools, _) = engine();
    let zero = probe::probe(&tools, &src, &CancellationToken::new()).await.unwrap().zero_point();
    let plan = plan_of(&[&src], opts(d.path(), Mode::Accurate)).await;
    let starts: Vec<_> = plan.jobs.iter().map(|j| j.requested.start).collect();
    assert_eq!(starts, [secs(0.0), secs(3.0).saturating_sub(zero)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_chapters_is_a_warning_and_alone_leaves_nothing() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let plain = fixture(Fixture::Land6);
    let plan = plan_of(&[&plain], opts(d.path(), Mode::Fast)).await;
    assert!(plan.jobs.is_empty());
    assert!(plan.no_chapters_only(), "{:?}", plan.issues);

    let ch = fixture(Fixture::Chapters5Mkv);
    let plan = plan_of(&[&plain, &ch], opts(d.path(), Mode::Fast)).await;
    assert_eq!(plan.jobs.len(), 5);
    assert!(!plan.has_errors(), "{:?}", plan.issues);
    let warned: Vec<_> = plan.issues.iter().filter(|i| i.code == IssueCode::NoChapters).collect();
    assert_eq!(warned.len(), 1);
    assert_eq!(warned[0].severity, Severity::Warning);
}

/// FR-013: chapter clips go through every existing option.
#[tokio::test(flavor = "multi_thread")]
async fn chapter_clips_take_every_option() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Chapters5Mp4);
    let out = d.path().join("out");
    let variants = [
        ("smart", Options { mode: Mode::Smart, ..opts(&out, Mode::Smart) }),
        ("fit", Options { fit: Some(FitOptions::default()), ..opts(&out, Mode::Accurate) }),
        ("gif", Options { gif: Some(GifOptions::default()), ..opts(&out, Mode::Accurate) }),
        ("upscale", Options { upscale: Some(UpscaleOptions::default()), ..opts(&out, Mode::Accurate) }),
    ];
    for (what, o) in variants {
        let plan = plan_of(&[&src], o).await;
        assert!(!plan.has_errors(), "{what}: {:?}", plan.issues);
        assert_eq!(plan.jobs.len(), 5, "{what}");
    }

    // One chapter as a GIF, run to a verified output.
    let req = BatchRequest {
        defaults: Options { gif: Some(GifOptions::default()), ..opts(&out, Mode::Accurate) },
        sources: vec![SourceRequest {
            path: src.clone(),
            cuts: CutSource::Chapters { select: ChapterSelect { numbers: vec![5..=5], titles: vec![] } },
            start_timecode: None,
            overrides: PartialOptions::default(),
            origin: Origin::Cli,
        }],
    };
    let (tools, caps) = engine();
    let plan = make_plan(&req, &tools, &caps).await;
    assert_eq!(plan.jobs.len(), 1, "{:?}", plan.issues);
    let (summary, _) = run_plan(plan, tools, &d.path().join("state")).await;
    assert_eq!((summary.succeeded, summary.failed), (1, 0), "{summary:?}");
    assert!(matches!(summary.jobs[0].outcome, JobOutcome::Succeeded { .. }), "{summary:?}");
}
