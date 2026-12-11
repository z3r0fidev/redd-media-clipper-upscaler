//! T025 (006, US2): SC-001's frame matrix. Every rate and container, cut by timecode and by
//! frame number in accurate and smart modes, gives exactly the requested frames (research R5).

mod common;

use std::path::Path;

use common::*;
use rmedia_core::plan::Plan;
use rmedia_core::request::{
    BatchRequest, ClipRequest, CutSource, Mode, Options, Origin, PartialOptions, SourceRequest,
};
use rmedia_core::time::{EndRef, TimeRef};
use rmedia_testkit::{Container, Fixture, Rate, fixture, read_frame_numbers, require_engine};

fn request(src: &Path, start: TimeRef, end: EndRef, opts: Options) -> BatchRequest {
    BatchRequest {
        defaults: opts,
        sources: vec![SourceRequest {
            path: src.to_path_buf(),
            cuts: CutSource::Clips(vec![ClipRequest {
                start,
                end,
                name: None,
                overrides: PartialOptions::default(),
                origin: Origin::Cli,
                from: None,
            }]),
            start_timecode: None,
            overrides: PartialOptions::default(),
            origin: Origin::Cli,
        }],
    }
}

async fn plan_of(req: &BatchRequest) -> Plan {
    let (tools, caps) = engine();
    make_plan(req, &tools, &caps).await
}

/// Cuts and returns the frame numbers of the output.
async fn cut(src: &Path, start: TimeRef, end: EndRef, mode: Mode, out: &Path) -> (Plan, Vec<u32>) {
    let plan = plan_of(&request(src, start, end, opts(out, mode))).await;
    assert!(!plan.has_errors(), "{:?}", plan.issues);
    let (tools, _) = engine();
    let (summary, _) = run_plan(plan.clone(), tools, &out.join(".state")).await;
    assert_eq!((summary.succeeded, summary.failed), (1, 0), "{summary:?}");
    (plan.clone(), read_frame_numbers(&plan.jobs[0].output))
}

/// Whether a cut of `[first, end)` gave the right frames. Exact on the bundled engine and on
/// MP4. On ffmpeg 6.1 (CI's minimum engine) MKV cuts are one frame off at an end: below 50 fps
/// the last frame is dropped; at 50 fps and above the window starts and ends one frame early.
/// Both come from 6.1 rounding to MKV's millisecond timestamps (progress.md, "ffmpeg 6.1 and
/// MKV"). Exact frames are a bundled-engine guarantee, as other exact-timing checks are.
fn frames_ok(container: Container, frames: &[u32], first: u32, end: u32) -> bool {
    let (Some(&a), Some(&b)) = (frames.first(), frames.last()) else { return false };
    let contiguous = frames.len() == (b + 1).saturating_sub(a) as usize;
    let loose = container == Container::Mkv && !rmedia_testkit::bundled_engine();
    contiguous
        && if loose {
            (a + 1 >= first && a <= first) && (b + 2 >= end && b < end) && b > a
        } else {
            a == first && b == end - 1
        }
}

fn tc(nominal: u32, frame: u32) -> TimeRef {
    let (s, f) = (frame / nominal, frame % nominal);
    TimeRef::parse(&format!("00:00:{s:02}:{f:02}")).unwrap()
}

/// SC-001: `[2 s + 3 frames, 4 s + 7 frames)` as timecode and as `Nf`, accurate and smart, on
/// every rate in MKV and MP4: the first frame is the requested one, the last is `end − 1`.
#[tokio::test(flavor = "multi_thread")]
async fn every_rate_and_container_cuts_the_requested_frames() {
    require_engine!("libx264");
    let mut failures = Vec::new();
    let mut table = Vec::new();
    for rate in Rate::ALL {
        let (num, den) = rate.fraction();
        let nominal = (f64::from(num) / f64::from(den)).round() as u32;
        let (first, end) = (2 * nominal + 3, 4 * nominal + 7);
        for container in Container::ALL {
            let src = fixture(Fixture::RateMatrix(rate, container));
            for mode in [Mode::Accurate, Mode::Smart] {
                for (form, start, stop) in [
                    ("timecode", tc(nominal, first), tc(nominal, end)),
                    ("frames", TimeRef::Frame(u64::from(first)), TimeRef::Frame(u64::from(end))),
                ] {
                    let d = tempfile::tempdir().unwrap();
                    let (_, frames) = cut(&src, start, EndRef::At(stop), mode, d.path()).await;
                    let got = (frames.first().copied(), frames.last().copied(), frames.len());
                    let want = (Some(first), Some(end - 1), (end - first) as usize);
                    let row = format!("{rate:?} {container:?} {mode:?} {form}: got {got:?} want {want:?}");
                    if !frames_ok(container, &frames, first, end) {
                        failures.push(row.clone());
                    }
                    table.push(row);
                }
            }
        }
    }
    eprintln!("SC-001 frame matrix:\n{}", table.join("\n"));
    assert!(
        failures.is_empty(),
        "{} of {} cases wrong:\n{}",
        failures.len(),
        table.len(),
        failures.join("\n")
    );
}

/// Fast mode keeps its rule: it starts on the keyframe at or before the requested frame.
#[tokio::test(flavor = "multi_thread")]
async fn fast_mode_starts_on_the_keyframe_before() {
    require_engine!("libx264");
    let src = fixture(Fixture::RateMatrix(Rate::R25, Container::Mp4));
    let d = tempfile::tempdir().unwrap();
    let (_, frames) =
        cut(&src, TimeRef::Frame(53), EndRef::At(TimeRef::Frame(107)), Mode::Fast, d.path()).await;
    assert_eq!(frames.first(), Some(&50), "keyframes every 25 frames");
}

/// A clock time at a frame's start and that frame's number give the same frames, and
/// `requested` holds the exact frame time (rounded down to the microsecond).
#[tokio::test(flavor = "multi_thread")]
async fn clock_time_and_frame_number_agree() {
    require_engine!("libx264");
    for container in Container::ALL {
        let src = fixture(Fixture::RateMatrix(Rate::R2997, container));
        let d1 = tempfile::tempdir().unwrap();
        let d2 = tempfile::tempdir().unwrap();
        let (p, by_frame) =
            cut(&src, TimeRef::Frame(63), EndRef::At(TimeRef::Frame(127)), Mode::Accurate, d1.path()).await;
        // Frame 63 starts at 63 × 1001/30000 = 2.1021 s; frame 127 at 4.237566… s.
        assert_eq!(p.jobs[0].requested.start, rmedia_core::Ts::from_micros(2_102_100));
        assert_eq!(p.jobs[0].requested.end, rmedia_core::Ts::from_micros(4_237_566));
        let clock = |us: i64| TimeRef::Clock(rmedia_core::Ts::from_micros(us));
        let (_, by_clock) =
            cut(&src, clock(2_102_100), EndRef::At(clock(4_237_566)), Mode::Accurate, d2.path()).await;
        assert_eq!(by_frame, by_clock, "{container:?}");
        assert!(frames_ok(container, &by_frame, 63, 127), "{container:?}: {by_frame:?}");
    }
}

/// Smart cut from and to keyframes by frame number copies only, like the equal clock times.
#[tokio::test(flavor = "multi_thread")]
async fn smart_cut_on_keyframes_by_frame_is_copy_only() {
    require_engine!("libx264");
    // 29.97 fps MKV is left out: its millisecond timestamps alternate 33 and 34 ms, which smart
    // cut treats as variable frame rate and cuts in accurate mode (a 004 limitation, recorded
    // in progress.md).
    for (rate, container) in
        [(Rate::R2997, Container::Mp4), (Rate::R25, Container::Mkv), (Rate::R25, Container::Mp4)]
    {
        let src = fixture(Fixture::RateMatrix(rate, container));
        let d = tempfile::tempdir().unwrap();
        let by_frame = plan_of(&request(
            &src,
            TimeRef::Frame(50),
            EndRef::At(TimeRef::Frame(125)),
            opts(d.path(), Mode::Smart),
        ))
        .await;
        let s = by_frame.jobs[0]
            .smart
            .clone()
            .unwrap_or_else(|| panic!("{rate:?} {container:?}: no smart summary"));
        assert!(s.copy.is_some() && s.head.is_none() && s.tail.is_none(), "{rate:?} {container:?}: {s:?}");
        // The same frames as clock times: the same copied share.
        let (num, den) = rate.fraction();
        let at = |n: i64| {
            TimeRef::Clock(rmedia_core::Ts::from_micros(n * 1_000_000 * i64::from(den) / i64::from(num)))
        };
        let by_clock =
            plan_of(&request(&src, at(50), EndRef::At(at(125)), opts(d.path(), Mode::Smart))).await;
        assert_eq!(
            by_clock.jobs[0].smart.as_ref().and_then(|s| s.copied_share),
            s.copied_share,
            "{rate:?} {container:?}"
        );
    }
}

/// Senior review 006 US2 M3: 90 kHz MPEG-TS times starting at one hour round differently per
/// frame; 30 consecutive starts at 29.97 fps each cut exactly three frames.
#[tokio::test(flavor = "multi_thread")]
async fn consecutive_starts_on_an_offset_ts_are_exact() {
    require_engine!("libx264");
    let src = fixture(Fixture::BarsOffsetTs);
    let mut wrong = Vec::new();
    for n in 40..70u64 {
        let d = tempfile::tempdir().unwrap();
        let (_, got) =
            cut(&src, TimeRef::Frame(n), EndRef::Duration(TimeRef::Frame(3)), Mode::Accurate, d.path()).await;
        let want: Vec<u32> = (n as u32..n as u32 + 3).collect();
        if got != want {
            wrong.push(format!("{n}f: got {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Senior review 006 US2 M3: a drop-frame cut across the one-minute boundary, where labels
/// `;00` and `;01` don't exist: `01:00:59;28` to `01:01:00;04` is frames 1798 to 1801.
#[tokio::test(flavor = "multi_thread")]
async fn drop_frame_cut_across_the_minute() {
    require_engine!("libx264");
    let src = fixture(Fixture::Bars2997Df);
    let d = tempfile::tempdir().unwrap();
    let t = |s: &str| TimeRef::parse(s).unwrap();
    let (p, got) = cut(&src, t("01:00:59;28"), EndRef::At(t("01:01:00;04")), Mode::Accurate, d.path()).await;
    assert_eq!(
        p.jobs[0].frames.unwrap(),
        rmedia_core::plan::FrameNumbers { start: Some(1798), end: Some(1802) }
    );
    assert_eq!(got, [1798, 1799, 1800, 1801]);
}
