//! T055 (006, US5), core side: `cutlist::expand` turns chapters and cut lists into explicit
//! clips that plan exactly as the declarative sources do (SC-006).

mod common;

use std::path::{Path, PathBuf};

use common::*;
use rmedia_core::cutlist::{self, EntryNote, expand::expand};
use rmedia_core::plan::Plan;
use rmedia_core::request::{BatchRequest, CutSource, Mode, Origin, PartialOptions, SourceRequest};
use rmedia_testkit::{Fixture, fixture, require_engine};
use tokio_util::sync::CancellationToken;

const EDL: &str = "TITLE: dissolve test\nFCM: NON-DROP FRAME\n\
001  AX V C 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n* FROM CLIP NAME: a.mkv\n\
002  AX V C 01:00:03:00 01:00:03:00 01:00:01:00 01:00:01:00\n\
002  AX V D 010 01:00:05:05 01:00:06:00 01:00:01:00 01:00:02:00\n* FROM CLIP NAME: a.mkv\n* TO CLIP NAME: a.mkv\n";

fn source(path: &Path, cuts: CutSource) -> SourceRequest {
    SourceRequest {
        path: path.to_path_buf(),
        cuts,
        start_timecode: None,
        overrides: PartialOptions::default(),
        origin: Origin::Gui,
    }
}

/// Each job's output name, start and end.
fn spans(p: &Plan) -> Vec<(String, i64, i64)> {
    p.jobs
        .iter()
        .map(|j| {
            (
                j.output.file_name().unwrap().to_string_lossy().into_owned(),
                j.requested.start.as_micros(),
                j.requested.end.as_micros(),
            )
        })
        .collect()
}

#[tokio::test]
async fn expanded_clips_plan_as_the_lists_do() {
    require_engine!("libx264");
    let (tools, caps) = engine();
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("out");
    let a = d.path().join("a.mkv");
    std::fs::copy(fixture(Fixture::Tc25Ndf), &a).unwrap();
    let edl = d.path().join("cuts.edl");
    std::fs::write(&edl, EDL).unwrap();
    let yt = d.path().join("yt.txt");
    std::fs::write(&yt, "0:00 Intro\n0:20 Middle\n0:40 End\n").unwrap();
    let load = |p: &PathBuf| cutlist::load(p, None, None).unwrap();
    let load_yt = cutlist::load(&yt, Some(cutlist::CutListKind::YouTube), None).unwrap();
    let declarative = BatchRequest {
        defaults: opts(&out, Mode::Accurate),
        sources: vec![
            source(&fixture(Fixture::Chapters5Mkv), CutSource::Chapters { select: Default::default() }),
            source(&a, load(&edl)),
            source(&fixture(Fixture::Gop50Mp4), load_yt),
        ],
    };
    let planned = make_plan(&declarative, &tools, &caps).await;
    assert!(!planned.has_errors(), "{:?}", planned.issues);

    // A source that is already clips is kept as it is and never probed.
    let mut with_clips = declarative.clone();
    let ghost = PathBuf::from("/nowhere/ghost.mp4");
    with_clips
        .sources
        .insert(1, source(&ghost, CutSource::Clips(vec![clip(1.0, rmedia_core::EndSpec::EndOfMedia)])));
    let x = expand(&with_clips, &tools, &caps, &CancellationToken::new()).await.unwrap();
    assert_eq!(x.request.sources[1], with_clips.sources[1]);
    assert_eq!(x.reports.len(), 3, "a report per chapters or cut-list source");
    x.request.sources.iter().for_each(|s| assert!(matches!(s.cuts, CutSource::Clips(_)), "{s:?}"));

    // Without the ghost, the explicit clips plan to the same outputs, starts and ends.
    let mut explicit = x.request.clone();
    explicit.sources.remove(1);
    let again = make_plan(&explicit, &tools, &caps).await;
    assert!(!again.has_errors(), "{:?}", again.issues);
    assert_eq!(spans(&again), spans(&planned));

    // Each clip keeps its name and where it came from, transitions included.
    let ch = explicit.sources[0].clips();
    assert_eq!(ch.len(), 5);
    let first = ch[0].from.as_ref().unwrap();
    assert!(matches!(first.origin, Origin::Chapter { number: 1, .. }), "{first:?}");
    let edl_clips = explicit.sources[1].clips();
    assert_eq!(edl_clips.len(), 2);
    let dissolve = edl_clips[1].from.as_ref().unwrap();
    assert!(matches!(dissolve.origin, Origin::EdlEvent { event: 2, .. }), "{dissolve:?}");
    assert_eq!(dissolve.transition, Some(EntryNote::Dissolve { frames: 10 }));
    assert_eq!(edl_clips[0].name.as_deref(), Some("a"), "{edl_clips:?}");
    let yt_clips = explicit.sources[2].clips();
    assert_eq!(
        yt_clips.iter().map(|c| c.name.as_deref().unwrap()).collect::<Vec<_>>(),
        ["Intro", "Middle", "End"]
    );
    assert!(matches!(yt_clips[2].from.as_ref().unwrap().origin, Origin::ListLine { line: 3, .. }));
}

#[tokio::test]
async fn expanding_reports_what_the_cli_refuses() {
    require_engine!("libx264");
    let (tools, caps) = engine();
    let d = tempfile::tempdir().unwrap();
    let edl = d.path().join("cuts.edl");
    std::fs::write(&edl, EDL).unwrap();
    // No chapters: refused with NO_CHAPTERS when that's all there is.
    let none = BatchRequest {
        defaults: Default::default(),
        sources: vec![source(&fixture(Fixture::Land6), CutSource::Chapters { select: Default::default() })],
    };
    let e = expand(&none, &tools, &caps, &CancellationToken::new()).await.unwrap_err();
    assert!(e.iter().any(|i| i.code == rmedia_core::error::IssueCode::NoChapters), "{e:?}");
    // Every event outside the video (no start timecode on this one): the CLI's refusal.
    let wrong = BatchRequest {
        defaults: Default::default(),
        sources: vec![source(&fixture(Fixture::Gop50Mp4), cutlist::load(&edl, None, Some("a.mkv")).unwrap())],
    };
    let e = expand(&wrong, &tools, &caps, &CancellationToken::new()).await.unwrap_err();
    assert!(e.iter().any(|i| i.message.contains("falls outside")), "{e:?}");
}
