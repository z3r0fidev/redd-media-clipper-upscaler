//! T006/T007 (006): chapters and the start-timecode tag read from real files made by the
//! testkit's chapter fixtures (research R2, R6).

mod common;

use common::*;
use rmedia_core::probe::{self, MediaInfo};
use rmedia_core::time::Ts;
use rmedia_testkit::{Fixture, fixture, require_engine};
use tokio_util::sync::CancellationToken;

async fn probe_of(kind: Fixture) -> MediaInfo {
    let (tools, _) = engine();
    probe::probe(&tools, &fixture(kind), &CancellationToken::new()).await.unwrap()
}

fn s(secs: f64) -> Ts {
    Ts::from_secs_f64(secs)
}

#[tokio::test(flavor = "multi_thread")]
async fn five_chapters_with_awkward_titles_in_mkv_and_mp4() {
    require_engine!("libx264");
    for kind in [Fixture::Chapters5Mkv, Fixture::Chapters5Mp4] {
        let m = probe_of(kind).await;
        let got: Vec<_> = m.chapters.iter().map(|c| (c.number, c.start, c.end)).collect();
        let want: Vec<_> = (0..5).map(|i| (i + 1, s(2.0 * i as f64), s(2.0 * (i + 1) as f64))).collect();
        assert_eq!(got, want, "{kind:?}");
        let titles: Vec<_> = m.chapters.iter().map(|c| c.title.as_deref().unwrap_or("")).collect();
        assert_eq!(
            titles,
            ["Intro = café", "日本語 / slash: \"q\"", "Émoji \u{1b}[2J🎬", "a/b:c*?", "Outro"],
            "{kind:?}"
        );
        assert_eq!(m.timecode_tag, None, "{kind:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn many_duplicate_and_zero_length_chapters() {
    require_engine!("libx264");
    let m = probe_of(Fixture::Chapters20Mkv).await;
    assert_eq!(m.chapters.len(), 20);
    assert_eq!((m.chapters[19].start, m.chapters[19].end), (s(38.0), s(40.0)));
    assert_eq!(m.chapters[19].title.as_deref(), Some("Part 20"));

    let m = probe_of(Fixture::ChaptersDupTitles).await;
    assert!(m.chapters.iter().all(|c| c.title.as_deref() == Some("Part")) && m.chapters.len() == 3);

    let m = probe_of(Fixture::ChapterZeroLen).await;
    let got: Vec<_> = m.chapters.iter().map(|c| (c.start, c.end, c.title.as_deref())).collect();
    assert_eq!(
        got,
        [(s(0.0), s(2.0), Some("A")), (s(2.5), s(2.5), Some("Empty")), (s(3.0), s(6.0), Some("B"))]
    );
}

/// Chapters stay on the container timeline; the video starts later (the planner shifts them by
/// `zero_point()`, research R6).
#[tokio::test(flavor = "multi_thread")]
async fn offset_video_keeps_chapters_on_the_container_timeline() {
    require_engine!("libx264");
    let m = probe_of(Fixture::ChaptersOffsetMp4).await;
    // About 0.5 s (the muxer may move it by a frame); what matters is that it isn't 0.
    let zero = m.zero_point();
    assert!(zero > s(0.4) && zero < s(0.6), "video start {zero:?}");
    let got: Vec<_> = m.chapters.iter().map(|c| (c.start, c.end)).collect();
    assert_eq!(got, [(s(0.0), s(3.0)), (s(3.0), s(6.0))]);
}

#[tokio::test(flavor = "multi_thread")]
async fn files_without_chapters_have_none() {
    require_engine!("libx264");
    let m = probe_of(Fixture::Land6).await;
    assert!(m.chapters.is_empty());
    assert_eq!(m.timecode_tag, None);
}

/// T022: the timecode fixtures carry their start timecode where research R2 says (MP4: the
/// `tmcd` track or the video stream; MKV: the upper-case format tag).
#[tokio::test(flavor = "multi_thread")]
async fn timecode_fixtures_carry_their_tags() {
    require_engine!("libx264");
    let df = probe_of(Fixture::Tc2997Df).await;
    assert_eq!(df.timecode_tag.as_deref(), Some("01:00:00;00"));
    assert_eq!(df.first_video().unwrap().frame_rate, Some((30000, 1001)));
    let ndf = probe_of(Fixture::Tc25Ndf).await;
    assert_eq!(ndf.timecode_tag.as_deref(), Some("01:00:00:00"));
    assert_eq!(ndf.first_video().unwrap().frame_rate, Some((25, 1)));
}
