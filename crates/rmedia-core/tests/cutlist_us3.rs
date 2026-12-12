//! T036 (006, US3): EDL import against real media (spec Story 3's scenarios).

mod common;

use std::path::Path;

use common::*;
use rmedia_core::cutlist::edl;
use rmedia_core::plan::Plan;
use rmedia_core::request::{
    BatchRequest, CutSource, Mode, Options, Origin, PartialOptions, SourceRequest, StartTimecode,
};
use rmedia_testkit::{Container, Fixture, Rate, fixture, read_frame_numbers, require_engine};

fn request(srcs: &[&Path], edl_text: &str, tc: Option<StartTimecode>, opts: Options) -> BatchRequest {
    let list = edl::parse(Path::new("/w/cuts.edl"), edl_text).unwrap_or_else(|e| panic!("{e:?}"));
    BatchRequest {
        defaults: opts,
        sources: srcs
            .iter()
            .map(|s| SourceRequest {
                path: s.to_path_buf(),
                cuts: CutSource::List(list.clone()),
                start_timecode: tc.clone(),
                overrides: PartialOptions::default(),
                origin: Origin::Cli,
            })
            .collect(),
    }
}

async fn plan_of(req: &BatchRequest) -> Plan {
    let (tools, caps) = engine();
    make_plan(req, &tools, &caps).await
}

fn errors(p: &Plan) -> Vec<String> {
    p.issues
        .iter()
        .filter(|i| i.severity == rmedia_core::plan::Severity::Error)
        .map(|i| i.message.clone())
        .collect()
}

/// Four NDF cut events at 25 fps with start timecode 01:00:00:00: four clips, each holding
/// exactly the event's source in to out − 1 (scenario 1).
#[tokio::test(flavor = "multi_thread")]
async fn ndf_events_cut_exactly_their_frames() {
    require_engine!("libx264");
    let src = fixture(Fixture::RateMatrix(Rate::R25, Container::Mkv));
    let d = tempfile::tempdir().unwrap();
    let text = "TITLE: four cuts\nFCM: NON-DROP FRAME\n\
        001  AX V C 01:00:00:03 01:00:00:20 01:00:00:00 01:00:00:17\n\
        002  AX V C 01:00:01:07 01:00:02:01 01:00:00:17 01:00:01:11\n\
        003  AX V C 01:00:02:24 01:00:03:05 01:00:01:11 01:00:01:17\n\
        004  AX V C 01:00:04:10 01:00:05:15 01:00:01:17 01:00:02:22\n";
    let tc = Some(StartTimecode::parse("01:00:00:00").unwrap());
    let p = plan_of(&request(&[&src], text, tc, opts(d.path(), Mode::Accurate))).await;
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert_eq!(p.jobs.len(), 4);
    assert_eq!(p.cut_lists[0].title.as_deref(), Some("four cuts"));
    let (tools, _) = engine();
    let (summary, _) = run_plan(p.clone(), tools, &d.path().join(".state")).await;
    assert_eq!(summary.succeeded, 4, "{summary:?}");
    let want = [(3, 19), (32, 50), (74, 79), (110, 139)];
    for (j, (first, last)) in p.jobs.iter().zip(want) {
        let got = read_frame_numbers(&j.output);
        // ffmpeg 6.1 drops an MKV source's last frame at 25 fps (cutlist_frames.rs, `frames_ok`).
        let last_ok = got.last() == Some(&last)
            || (!rmedia_testkit::bundled_engine() && got.last() == Some(&(last - 1)));
        assert!(
            got.first() == Some(&first) && last_ok && got.len() == (got.last().unwrap() - first + 1) as usize,
            "{:?}: {got:?}",
            j.origin
        );
    }
}

/// A DF EDL on a 29.97 source with a `01:00:00;00` tag resolves as DF, across a minute
/// boundary (scenario 2).
#[tokio::test(flavor = "multi_thread")]
async fn df_events_resolve_as_drop_frame() {
    require_engine!("libx264");
    let src = fixture(Fixture::Bars2997Df);
    let d = tempfile::tempdir().unwrap();
    // The separator is `:` on purpose: FCM decides.
    let text = "FCM: DROP FRAME\n001  AX V C 01:00:59:28 01:01:00:04 00:00:00:00 00:00:00:04\n";
    let p = plan_of(&request(&[&src], text, None, opts(d.path(), Mode::Accurate))).await;
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert_eq!(
        p.jobs[0].frames.unwrap(),
        rmedia_core::plan::FrameNumbers { start: Some(1798), end: Some(1802) }
    );
    let (tools, _) = engine();
    let (summary, _) = run_plan(p.clone(), tools, &d.path().join(".state")).await;
    assert_eq!(summary.succeeded, 1, "{summary:?}");
    assert_eq!(read_frame_numbers(&p.jobs[0].output), [1798, 1799, 1800, 1801]);
}

/// A DF EDL on a 25 fps source is refused before anything is planned (scenario 4).
#[tokio::test(flavor = "multi_thread")]
async fn df_on_a_25_fps_source_is_refused() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let text = "FCM: DROP FRAME\n001  AX V C 01:00:01:00 01:00:02:00 00:00:00:00 00:00:01:00\n";
    let p =
        plan_of(&request(&[&fixture(Fixture::Tc25Ndf)], text, None, opts(d.path(), Mode::Accurate))).await;
    assert!(p.jobs.is_empty());
    assert_eq!(errors(&p).len(), 1, "{:?}", errors(&p));
    assert!(errors(&p)[0].contains("drop-frame exists only at 29.97"), "{:?}", errors(&p));
}

/// An EDL whose FCM disagrees with the video's start timecode is refused once, not counted from a
/// start in the other flavour (senior review 006 T064 M1); restating the start allows it.
#[tokio::test(flavor = "multi_thread")]
async fn an_edl_in_the_other_flavour_than_the_start_timecode_is_refused() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc2997Df); // start 01:00:00;00
    let text = "FCM: NON-DROP FRAME\n001  AX V C 01:00:01:00 01:00:02:00 00:00:00:00 00:00:01:00\n\
                002  AX V C 01:00:01:10 01:00:02:00 00:00:01:00 00:00:01:20\n";
    let p = plan_of(&request(&[&src], text, None, opts(d.path(), Mode::Accurate))).await;
    assert!(p.jobs.is_empty());
    assert_eq!(errors(&p).len(), 1, "{:?}", errors(&p));
    assert!(errors(&p)[0].contains("export the EDL in drop-frame"), "{:?}", errors(&p));
    let tc = Some(StartTimecode::parse("01:00:00:00").unwrap());
    let p = plan_of(&request(&[&src], text, tc, opts(d.path(), Mode::Accurate))).await;
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert_eq!(p.jobs[0].frames.unwrap().start, Some(30));
}

/// Every event outside the video: refused once, suggesting --start-timecode (scenario 5).
#[tokio::test(flavor = "multi_thread")]
async fn events_outside_the_video_suggest_start_timecode() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc25Ndf);
    // The editor's timeline: the file was given 10:00:00:00.
    let text = "001  AX V C 10:00:01:00 10:00:02:00 00:00:00:00 00:00:01:00\n\
                002  AX V C 10:00:03:00 10:00:04:00 00:00:01:00 00:00:02:00\n";
    let p = plan_of(&request(&[&src], text, None, opts(d.path(), Mode::Accurate))).await;
    assert_eq!(errors(&p).len(), 1, "{:?}", errors(&p));
    assert!(errors(&p)[0].contains("--start-timecode"), "{:?}", errors(&p));
    let tc = Some(StartTimecode::parse("10:00:00:00").unwrap());
    let p = plan_of(&request(&[&src], text, tc, opts(d.path(), Mode::Accurate))).await;
    assert!(errors(&p).is_empty() && p.jobs.len() == 2, "{:?}", errors(&p));
}

/// FR-013: EDL clips go through the existing pipeline: smart mode and upscaling plan.
#[tokio::test(flavor = "multi_thread")]
async fn edl_clips_take_smart_mode_and_upscaling() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc25Ndf);
    let text = "001  AX V C 01:00:02:00 01:00:06:00 00:00:00:00 00:00:04:00\n";
    let p = plan_of(&request(&[&src], text, None, opts(d.path(), Mode::Smart))).await;
    assert!(errors(&p).is_empty() && p.jobs[0].smart.is_some(), "{:?}", errors(&p));
    let mut o = opts(d.path(), Mode::Accurate);
    o.upscale = Some(rmedia_core::upscale::UpscaleOptions {
        tier: rmedia_core::upscale::TierChoice::Cpu,
        ..Default::default()
    });
    let p = plan_of(&request(&[&src], text, None, o)).await;
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert!(matches!(p.jobs[0].spec, rmedia_core::plan::JobSpec::Upscale(_)));
}

/// FR-016: one EDL naming two sources, applied to both: each cuts its own events. Each source's
/// events are in its own flavour (the drop-frame video's under `FCM: DROP FRAME`).
#[tokio::test(flavor = "multi_thread")]
async fn two_inputs_each_cut_their_own_events() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let a = fixture(Fixture::Tc25Ndf);
    let b = fixture(Fixture::Tc2997Df);
    let (an, bn) = (a.file_name().unwrap().to_string_lossy(), b.file_name().unwrap().to_string_lossy());
    let text = format!(
        "001  A V C 01:00:01:00 01:00:02:00 00:00:00:00 00:00:01:00\n* FROM CLIP NAME: {an}\n\
         FCM: DROP FRAME\n002  B V C 01:00:03;00 01:00:04;00 00:00:01:00 00:00:02:00\n* FROM CLIP NAME: {bn}\n\
         FCM: NON-DROP FRAME\n003  A V C 01:00:05:00 01:00:06:00 00:00:02:00 00:00:03:00\n* FROM CLIP NAME: {an}\n"
    );
    let p = plan_of(&request(&[&a, &b], &text, None, opts(d.path(), Mode::Accurate))).await;
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let per: Vec<_> = p
        .cut_lists
        .iter()
        .map(|c| (c.clips, c.skipped.iter().map(|s| s.code.as_str()).collect::<Vec<_>>()))
        .collect();
    assert_eq!(per, [(2, vec!["EDL_OTHER_SOURCE"]), (1, vec!["EDL_OTHER_SOURCE", "EDL_OTHER_SOURCE"])]);
}

/// One source identity and two inputs, neither matching: refused with an --edl-source hint.
#[tokio::test(flavor = "multi_thread")]
async fn a_single_source_matching_no_input_is_refused() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let text =
        "001  AX V C 01:00:01:00 01:00:02:00 00:00:00:00 00:00:01:00\n* FROM CLIP NAME: elsewhere.mov\n";
    let srcs = [fixture(Fixture::Tc25Ndf), fixture(Fixture::Tc2997Df)];
    let p = plan_of(&request(&[&srcs[0], &srcs[1]], text, None, opts(d.path(), Mode::Accurate))).await;
    assert_eq!(errors(&p).len(), 1, "{:?}", errors(&p));
    assert!(
        errors(&p)[0].contains("\"elsewhere.mov\"") && errors(&p)[0].contains("--edl-source"),
        "{:?}",
        errors(&p)
    );
    // With one input, the single source applies to it whatever its name.
    let p = plan_of(&request(&[&srcs[0]], text, None, opts(d.path(), Mode::Accurate))).await;
    assert!(errors(&p).is_empty() && p.jobs.len() == 1, "{:?}", errors(&p));
}

/// Senior review 006 US3 M3: one event before the start and one inside: no refusal; the first
/// is an error with its reason, the second plans.
#[tokio::test(flavor = "multi_thread")]
async fn mixed_events_are_reported_one_by_one() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let text = "001  AX V C 00:59:59:00 01:00:00:10 00:00:00:00 00:00:01:00\n\
                002  AX V C 01:00:03:00 01:00:04:00 00:00:01:00 00:00:02:00\n";
    let p =
        plan_of(&request(&[&fixture(Fixture::Tc25Ndf)], text, None, opts(d.path(), Mode::Accurate))).await;
    assert_eq!(p.jobs.len(), 1);
    assert_eq!(errors(&p).len(), 1, "{:?}", errors(&p));
    assert!(errors(&p)[0].contains("before the video's start timecode"), "{:?}", errors(&p));
}

/// Senior review 006 US3 M6: the input that matches a single-source EDL plans nothing (every
/// event outside it): that is the error, not "matches no input".
#[tokio::test(flavor = "multi_thread")]
async fn a_matching_input_with_failing_events_is_not_called_unmatched() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let a = fixture(Fixture::Tc25Ndf);
    let name = a.file_name().unwrap().to_string_lossy().into_owned();
    let text =
        format!("001  AX V C 10:00:01:00 10:00:02:00 00:00:00:00 00:00:01:00\n* FROM CLIP NAME: {name}\n");
    let srcs = [a, fixture(Fixture::Tc2997Df)];
    let p = plan_of(&request(&[&srcs[0], &srcs[1]], &text, None, opts(d.path(), Mode::Accurate))).await;
    assert_eq!(errors(&p).len(), 1, "{:?}", errors(&p));
    assert!(
        errors(&p)[0].contains("--start-timecode") && !errors(&p)[0].contains("matches no input"),
        "{:?}",
        errors(&p)
    );
}
