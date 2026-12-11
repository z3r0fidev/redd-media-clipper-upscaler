//! T026 (006, US2): timecode and frame numbers against real sources (spec Story 2's scenarios).

mod common;

use std::path::Path;

use common::*;
use rmedia_core::Ts;
use rmedia_core::input::{manifest_csv, manifest_json};
use rmedia_core::plan::Plan;
use rmedia_core::request::{
    BatchRequest, ClipRequest, CutSource, Mode, Origin, PartialOptions, SourceRequest, StartTimecode,
};
use rmedia_core::time::{EndRef, TimeRef};
use rmedia_testkit::{Fixture, fixture, require_engine};
use tokio_util::sync::CancellationToken;

fn one(src: &Path, start: &str, end: EndRef, tc: Option<StartTimecode>, out: &Path) -> BatchRequest {
    BatchRequest {
        defaults: opts(out, Mode::Accurate),
        sources: vec![SourceRequest {
            path: src.to_path_buf(),
            cuts: CutSource::Clips(vec![ClipRequest {
                start: TimeRef::parse(start).unwrap(),
                end,
                name: None,
                overrides: PartialOptions::default(),
                origin: Origin::Cli,
                from: None,
            }]),
            start_timecode: tc,
            overrides: PartialOptions::default(),
            origin: Origin::Cli,
        }],
    }
}

async fn plan_of(req: &BatchRequest) -> Plan {
    let (tools, caps) = engine();
    make_plan(req, &tools, &caps).await
}

fn errors(p: &Plan) -> Vec<String> {
    p.issues.iter().map(|i| i.message.clone()).collect()
}

/// Scenario 2: drop-frame timecode on a 29.97 source with a `01:00:00;00` tag.
#[tokio::test(flavor = "multi_thread")]
async fn drop_frame_timecode_on_a_2997_source() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc2997Df);
    let p = plan_of(&one(&src, "01:01:00;02", EndRef::EndOfMedia, None, d.path())).await;
    assert!(!p.has_errors(), "{:?}", errors(&p));
    let j = &p.jobs[0];
    // Frame 1800 starts at 1800 × 1001/30000 = 60.06 s.
    assert_eq!((j.frames.unwrap().start, j.requested.start), (Some(1800), Ts::from_micros(60_060_000)));
    assert_eq!(j.written.as_ref().unwrap().start.as_deref(), Some("01:01:00;02"));

    let p = plan_of(&one(&src, "01:01:00;00", EndRef::EndOfMedia, None, d.path())).await;
    assert!(p.has_errors());
    assert!(errors(&p)[0].contains("skips frames 00 to 01"), "{:?}", errors(&p));
}

/// Scenarios 3 and 4: non-drop-frame timecode against an MKV's tag, and `--start-timecode none`.
#[tokio::test(flavor = "multi_thread")]
async fn start_timecode_from_the_tag_and_overridden() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc25Ndf);
    let p = plan_of(&one(&src, "01:00:10:00", EndRef::EndOfMedia, None, d.path())).await;
    assert_eq!(p.jobs[0].requested.start, Ts::from_micros(10_000_000), "{:?}", errors(&p));
    let p =
        plan_of(&one(&src, "00:00:10:00", EndRef::EndOfMedia, Some(StartTimecode::Ignore), d.path())).await;
    assert_eq!(p.jobs[0].requested.start, Ts::from_micros(10_000_000), "{:?}", errors(&p));
    // Before the tag's start: refused with the reason.
    let p = plan_of(&one(&src, "00:00:10:00", EndRef::EndOfMedia, None, d.path())).await;
    assert!(errors(&p)[0].contains("before the video's start timecode"), "{:?}", errors(&p));
}

/// Scenario 5: `-d 150f` cuts 150 frames.
#[tokio::test(flavor = "multi_thread")]
async fn a_length_in_frames() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc25Ndf);
    let req = one(&src, "2", EndRef::Duration(TimeRef::Frame(150)), None, d.path());
    let p = plan_of(&req).await;
    assert_eq!(p.jobs[0].requested.end - p.jobs[0].requested.start, Ts::from_micros(6_000_000));
    let (tools, _) = engine();
    let (summary, _) = run_plan(p.clone(), tools.clone(), &d.path().join(".state")).await;
    assert_eq!(summary.failed, 0, "{summary:?}");
    assert_eq!(rmedia_testkit::frame_count(&p.jobs[0].output), 150);
}

/// Scenario 7: timecode or frames on an audio-only source are refused, with the reason.
#[tokio::test(flavor = "multi_thread")]
async fn audio_only_sources_refuse_frames() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::CoverArtM4a);
    for start in ["10f", "00:00:01:00"] {
        let p = plan_of(&one(&src, start, EndRef::EndOfMedia, None, d.path())).await;
        assert!(p.has_errors() && p.jobs.is_empty(), "{start}: {:?}", errors(&p));
        assert!(errors(&p).iter().any(|e| e.contains("no video stream")), "{start}: {:?}", errors(&p));
    }
}

/// VFR frame numbers use the real frame times.
#[tokio::test(flavor = "multi_thread")]
async fn vfr_frame_numbers_use_the_real_frame_times() {
    require_engine!("libx264");
    let (tools, _) = engine();
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::VfrMp4);
    let media = rmedia_core::probe::probe(&tools, &src, &CancellationToken::new()).await.unwrap();
    let times =
        rmedia_core::smart::keyframes::frame_times_until(&tools, &media, 57, &CancellationToken::new())
            .await
            .unwrap();
    let p = plan_of(&one(&src, "57f", EndRef::Duration(TimeRef::Frame(20)), None, d.path())).await;
    assert!(!p.has_errors(), "{:?}", errors(&p));
    assert_eq!(p.jobs[0].requested.start, times[57]);
    assert_eq!(p.jobs[0].frames.unwrap(), rmedia_core::plan::FrameNumbers { start: Some(57), end: Some(77) });
}

/// Scenario 6: JSON and CSV manifests resolve timecode against each source's own rate, with
/// the manifest's `start_timecode`.
#[tokio::test(flavor = "multi_thread")]
async fn manifests_resolve_per_source() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let (df, ndf) = (fixture(Fixture::Tc2997Df), fixture(Fixture::Tc25Ndf));
    let json = format!(
        r#"{{"version":1,"videos":[
            {{"input":{df:?},"clips":[{{"start":"01:01:00;02","duration":"30f"}}]}},
            {{"input":{ndf:?},"start_timecode":"none","clips":[{{"start":"00:00:10:00","end":"300f"}}]}}]}}"#
    );
    let o = opts(d.path(), Mode::Accurate);
    let req = manifest_json::parse(&d.path().join("m.json"), &json, &o).unwrap();
    let p = plan_of(&req).await;
    assert!(!p.has_errors(), "{:?}", errors(&p));
    let starts: Vec<_> = p.jobs.iter().map(|j| (j.requested.start, j.requested.end)).collect();
    assert_eq!(starts[0].0, Ts::from_micros(60_060_000));
    assert_eq!(starts[1], (Ts::from_micros(10_000_000), Ts::from_micros(12_000_000)));

    let csv = format!(
        "input,start,end,start_timecode\n{},01:01:00;02,01:01:01;00,\n{},00:00:10:00,00:00:11:00,none\n",
        df.display(),
        ndf.display()
    );
    let req = manifest_csv::parse(&d.path().join("m.csv"), &csv, &o).unwrap();
    let p = plan_of(&req).await;
    assert!(!p.has_errors(), "{:?}", errors(&p));
    assert_eq!(p.jobs[0].frames.unwrap().end, Some(1828));
    assert_eq!(p.jobs[1].requested.start, Ts::from_micros(10_000_000));
}

/// Senior review 006 US2 M2: on VFR, a length in frames after a timecode or a clock-time start
/// counts real frames from the first one shown at or after the start, reading as far as needed.
#[tokio::test(flavor = "multi_thread")]
async fn vfr_lengths_in_frames_after_any_start() {
    require_engine!("libx264");
    let (tools, _) = engine();
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::VfrMp4);
    let media = rmedia_core::probe::probe(&tools, &src, &CancellationToken::new()).await.unwrap();
    let times = rmedia_core::smart::keyframes::frame_times_until(
        &tools,
        &media,
        u64::MAX >> 40,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    for start in ["00:00:02:00", "2.5"] {
        let p = plan_of(&one(&src, start, EndRef::Duration(TimeRef::Frame(10)), None, d.path())).await;
        assert!(!p.has_errors(), "{start}: {:?}", errors(&p));
        let j = &p.jobs[0];
        let first = times.partition_point(|&t| t < j.requested.start);
        assert_eq!(j.requested.end, times[first + 10], "{start}");
        assert_eq!(j.frames.unwrap().end, Some(first as u64 + 10), "{start}");
    }
}

/// Senior review 006 US2 M4: drop-frame text is a position, not a length.
#[tokio::test(flavor = "multi_thread")]
async fn drop_frame_lengths_are_refused() {
    require_engine!("libx264");
    let d = tempfile::tempdir().unwrap();
    let src = fixture(Fixture::Tc2997Df);
    let p = plan_of(&one(
        &src,
        "01:00:10;00",
        EndRef::Duration(TimeRef::parse("00:00:01;00").unwrap()),
        None,
        d.path(),
    ))
    .await;
    assert!(errors(&p).iter().any(|e| e.contains("a length counts frames")), "{:?}", errors(&p));
}

/// Found in T033: an MP4 with a timecode track (camera footage) failed every clip, because
/// the copied `timecode` tag made the muxer add a `tmcd` track the check didn't expect. The
/// stale start timecode is dropped, and only media streams are counted.
#[tokio::test(flavor = "multi_thread")]
async fn sources_with_a_timecode_track_cut_in_every_mode() {
    require_engine!("libx264");
    let (tools, _) = engine();
    let src = fixture(Fixture::Tc2997Df);
    for mode in [Mode::Fast, Mode::Accurate, Mode::Smart] {
        let d = tempfile::tempdir().unwrap();
        let mut req = one(&src, "10", EndRef::Duration(TimeRef::parse("2").unwrap()), None, d.path());
        req.defaults = opts(d.path(), mode);
        let p = plan_of(&req).await;
        let (summary, _) = run_plan(p.clone(), tools.clone(), &d.path().join(".state")).await;
        assert_eq!(summary.succeeded, 1, "{mode:?}: {summary:?}");
        let out =
            rmedia_core::probe::probe(&tools, &p.jobs[0].output, &CancellationToken::new()).await.unwrap();
        assert_eq!(out.streams.len(), 1, "{mode:?}: no tmcd track");
    }
}
