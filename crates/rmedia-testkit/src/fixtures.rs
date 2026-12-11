//! The fixture catalog: every synthetic source the tests use, as FFmpeg lavfi recipes.

/// Fixture kinds (research.md R10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixture {
    /// 320x240 @ 25 fps, 60 s, keyframe every 2.000 s, B-frames, sine AAC audio.
    Gop50Mp4,
    /// 1920x1080 @ 30 fps, 60 s, keyframe every 2 s (for SC-001 timing).
    Hd60Mp4,
    /// MKV with 2 audio tracks and an SRT subtitle, 20 s.
    MultiMkv,
    /// VP9/Opus WebM, 10 s.
    SmallWebm,
    /// Video only, 10 s.
    NoAudioMp4,
    /// Variable frame rate MP4, ~20 s.
    VfrMp4,
    /// MPEG-TS whose timestamps start at 10 s.
    OffsetTs,
    /// Audio with cover art (not a video).
    CoverArtM4a,
    /// An MPEG-TS stream misnamed `.mp4` (approximate seeking despite the extension).
    MislabelledTs,
    /// 321x241 H.264 (odd dimensions; 4:2:0 encoders need even sizes).
    OddDimsMp4,
    /// A text file named .mp4.
    FakeMp4,
    /// A JPEG named .mp4 (a still image, not a video).
    PhotoMp4,
    // --- 002 (mobile upscaling) ----------------------------------------------------------------
    /// 1080x1920 @ 30 fps, 10 s, near-lossless, BT.709-tagged: the clean reference for VMAF.
    CleanPortrait,
    /// `CleanPortrait` scaled to 480x854 and compressed hard (x264 CRF 35): same content.
    DegradedPortrait,
    /// `CleanPortrait` scaled to 360x640 and compressed hard (x264 CRF 35).
    DegradedPortrait360,
    /// 480x854 @ 30 fps, 60 s, untagged (SC-003 bench).
    Portrait480Long,
    /// 320x240, 10 s, with two chapters and a title tag.
    ChaptersMp4,
    /// 1280x720, 10 s: an 80x80 magenta marker moving right at 150 px/s on gray for 6 s, then a
    /// hard cut to a blue-gray shot with the marker still at x=1000 (research R7).
    MovingMarker,
    /// 1280x720, 6 s: two magenta markers 1000 px apart (cannot fit one portrait crop).
    FarMarkers,
    /// `TinySource` remuxed with a 90° display rotation (coded 320x240, displayed 240x320).
    Rotated90,
    /// 720x576 with SAR 64:45 (anamorphic 16:9), 5 s.
    Anamorphic,
    /// 720x576, interlaced top field first, 5 s.
    Interlaced,
    /// 640x360 10-bit HEVC tagged BT.2020 / PQ (HDR10 signalling), 3 s.
    HdrTagged,
    /// 320x240 (≤ 240 lines: "tiny"), 3 s.
    TinySource,
    /// 320x240 @ 120 fps, 5 s.
    HighFps120,
    // --- 003 (GIF export) ----------------------------------------------------------------------
    /// 1280x720 @ 30 fps, 6 s, testsrc2 with sine AAC audio (the US1 default case).
    Land6,
    /// 1280x720 @ 30 fps, 10 s of zooming mandelbrot: busy detail that is hard to fit a budget.
    Busy10,
    /// 1280x720 @ 30 fps, 6 s: a white page with a grey grid and a blue bar sliding across.
    FlatUi,
    /// 1280x720 @ 30 fps, 6 s: one flat colour with a small 8x8 block moving (tiny deltas).
    Static6,
    /// 640x360 @ 30 fps, 3 s FFV1 `yuva420p` MKV: a 480x270 picture with a transparent margin
    /// whose hidden colour is red (a flatten that ignores alpha shows red, not black).
    Alpha,
    /// 640x360 @ 30 fps, 4 s (narrower than the 720 px GIF target).
    Narrow,
    /// 1280x720 @ 30 fps, 10 s: one flat colour inside the GIF sample windows (0.5–1.5, 4.5–5.5
    /// and 8.5–9.5 s) and zooming mandelbrot between them, so the samples underestimate the
    /// full encode (the search's retry, research R5).
    HiddenBusy10,
    /// 1280x720 @ 25 fps, 30 s H.264 (x264, 2 s closed GOPs, 3 B-frames) + AAC: the smart cut
    /// eligible source (feature 004).
    SmartMp4,
    /// `SmartMp4` remuxed to MOV.
    SmartMov,
    /// `SmartMp4` remuxed to Matroska.
    SmartMkv,
    /// `SmartMp4` remuxed to MPEG-TS (its timestamps start at 1.4 s).
    SmartTs,
    /// 1280x720 @ 25 fps, 20 s H.264 Baseline (no B-frames), no audio.
    SmartBaseline,
    /// 1920x1080 @ 25 fps, 75 s H.264 (2 s closed GOPs) + AAC: the smart-cut speed bench (SC-005).
    SmartHd60,
    /// 1280x720 @ 25 fps, 10 s H.264 with open GOPs (leading pictures after each keyframe).
    OpenGop,
    /// 640x360 @ 25 fps, 6 s H.264 High 10 (`yuv420p10le`).
    High10,
    /// 640x360 @ 25 fps, 6 s HEVC (libx265).
    HevcMp4,
    /// 1280x720 @ 25 fps, 20 s H.264 made with other encoder settings (preset slow, 4 references,
    /// 5 B-frames, 2 s GOPs) + AAC: smart cut's re-encoded parts cannot copy its parameter sets.
    OtherEncoder,
    // --- 005 (budgeted Reddit video) ---------------------------------------------------------
    /// 1920x1080 @ 30 fps, 30 s, testsrc2 with temporal noise (a budget really binds), stereo
    /// AAC.
    FitBusy,
    /// `FitBusy` without audio.
    FitNoAudio,
    /// `FitBusy` with 5.1 audio, 10 s.
    FitSurround,
    /// `FitBusy`, 2 s.
    FitShort,
    /// 3840x2160 @ 30 fps, 2 s, testsrc2 (no noise) with stereo AAC: fitted down to 1920.
    FitUhd,
    /// 640x360 @ 30000/1001 fps (29.97), 12 s, testsrc2 with stereo AAC: a length limit is not a
    /// whole number of frames.
    FitNtsc,
    // --- 006 (cut lists) ---------------------------------------------------------------------
    /// 320x240 @ 25 fps, 10 s with AAC, Matroska: five 2 s chapters whose titles need care
    /// (an escaped `=`, CJK, `/`, `:`, quotes, emoji, an ANSI escape, characters Windows refuses
    /// in file names; research R6).
    Chapters5Mkv,
    /// `Chapters5Mkv`'s chapters in MP4.
    Chapters5Mp4,
    /// 160x120 @ 25 fps, 40 s, Matroska: 20 chapters of 2 s (`Part 01`…`Part 20`; SC-003).
    Chapters20Mkv,
    /// 160x120 @ 25 fps, 6 s, Matroska: three 2 s chapters all titled `Part`.
    ChaptersDupTitles,
    /// 160x120 @ 25 fps, 6 s, Matroska: `A` [0, 2), a zero-length `Empty` at 2.5 s, `B` [3, 6).
    ChapterZeroLen,
    /// 320x240 @ 25 fps, 6 s MP4 with AAC whose video starts at about 0.5 s (`-itsoffset`), with
    /// chapters at [0, 3) and [3, 6) on the container timeline (the zero-point shift). (An MP4
    /// chapter track always starts at 0, so the first chapter can't start later.)
    ChaptersOffsetMp4,
    /// 160x120 @ 30000/1001 fps, 75 s, MP4 with the drop-frame start timecode `01:00:00;00`.
    Tc2997Df,
    /// 160x120 @ 25 fps, 15 s, MKV with the start timecode `01:00:00:00` (an upper-case
    /// `TIMECODE` format tag).
    Tc25Ndf,
    /// 320x240, 6 s, keyframes every 25 frames, sine AAC, at `Rate` in `Container`. Every frame
    /// carries its number as 16 bars across the top 16 rows ([`crate::read_frame_numbers`]).
    RateMatrix(Rate, Container),
    /// `RateMatrix(R2997, …)` as MPEG-TS (90 kHz times) whose timestamps start at one hour.
    BarsOffsetTs,
    /// 320x240 @ 29.97 fps, 62 s, MP4 with frame bars and the start timecode `01:00:00;00`, so
    /// a drop-frame cut can cross the one-minute boundary.
    Bars2997Df,
}

impl Fixture {
    pub(super) fn file_name(self) -> &'static str {
        match self {
            Fixture::Gop50Mp4 => "gop50.mp4",
            Fixture::Hd60Mp4 => "hd60.mp4",
            Fixture::MultiMkv => "multi.mkv",
            Fixture::SmallWebm => "small.webm",
            Fixture::NoAudioMp4 => "noaudio.mp4",
            Fixture::VfrMp4 => "vfr.mp4",
            Fixture::OffsetTs => "offset.ts",
            Fixture::CoverArtM4a => "coverart.m4a",
            Fixture::MislabelledTs => "mislabelled-ts.mp4",
            Fixture::OddDimsMp4 => "odd.mp4",
            Fixture::FakeMp4 => "fake.mp4",
            Fixture::PhotoMp4 => "photo.mp4",
            Fixture::CleanPortrait => "clean-portrait.mp4",
            Fixture::DegradedPortrait => "degraded-portrait.mp4",
            Fixture::DegradedPortrait360 => "degraded-portrait-360.mp4",
            Fixture::Portrait480Long => "portrait480-long.mp4",
            Fixture::ChaptersMp4 => "chapters.mp4",
            Fixture::MovingMarker => "moving-marker.mp4",
            Fixture::FarMarkers => "far-markers.mp4",
            Fixture::Rotated90 => "rotated90.mp4",
            Fixture::Anamorphic => "anamorphic.mp4",
            Fixture::Interlaced => "interlaced.mp4",
            Fixture::HdrTagged => "hdr10.mp4",
            Fixture::TinySource => "tiny.mp4",
            Fixture::HighFps120 => "fps120.mp4",
            Fixture::Land6 => "land6.mp4",
            Fixture::Busy10 => "busy10.mp4",
            Fixture::FlatUi => "flat-ui.mp4",
            Fixture::Static6 => "static6.mp4",
            Fixture::Alpha => "alpha.mkv",
            Fixture::Narrow => "narrow.mp4",
            Fixture::HiddenBusy10 => "hidden-busy10.mp4",
            Fixture::SmartMp4 => "smart.mp4",
            Fixture::SmartMov => "smart.mov",
            Fixture::SmartMkv => "smart.mkv",
            Fixture::SmartTs => "smart.ts",
            Fixture::SmartBaseline => "smart-baseline.mp4",
            Fixture::SmartHd60 => "smart-hd60.mp4",
            Fixture::OpenGop => "open-gop.mp4",
            Fixture::High10 => "high10.mp4",
            Fixture::HevcMp4 => "hevc.mp4",
            Fixture::OtherEncoder => "other-encoder.mp4",
            Fixture::FitBusy => "fit-busy.mp4",
            Fixture::FitNoAudio => "fit-noaudio.mp4",
            Fixture::FitSurround => "fit-surround.mp4",
            Fixture::FitShort => "fit-short.mp4",
            Fixture::FitUhd => "fit-uhd.mp4",
            Fixture::FitNtsc => "fit-ntsc.mp4",
            Fixture::Chapters5Mkv => "chapters5.mkv",
            Fixture::Chapters5Mp4 => "chapters5.mp4",
            Fixture::Chapters20Mkv => "chapters20.mkv",
            Fixture::ChaptersDupTitles => "chapters-dup.mkv",
            Fixture::ChapterZeroLen => "chapter-zero.mkv",
            Fixture::ChaptersOffsetMp4 => "chapters-offset.mp4",
            Fixture::Tc2997Df => "tc2997df.mp4",
            Fixture::Tc25Ndf => "tc25ndf.mkv",
            Fixture::RateMatrix(r, c) => leak(format!("rate-{}.{}", r.id(), c.ext())),
            Fixture::BarsOffsetTs => "bars-offset.ts",
            Fixture::Bars2997Df => "bars2997df.mp4",
        }
    }

    /// The fixture this one is made from (its path replaces `{src}` in [`Fixture::args`]).
    pub(super) fn derived_from(self) -> Option<Fixture> {
        match self {
            Fixture::DegradedPortrait | Fixture::DegradedPortrait360 => Some(Fixture::CleanPortrait),
            Fixture::Rotated90 => Some(Fixture::TinySource),
            Fixture::SmartMov | Fixture::SmartMkv | Fixture::SmartTs => Some(Fixture::SmartMp4),
            _ => None,
        }
    }

    /// The fixture's own ffmetadata (chapters), written to `{dir}/<file name>.meta` before
    /// ffmpeg runs and part of the fixture's hash.
    pub(super) fn metadata(self) -> Option<String> {
        let even = |n: u32, secs: u32, title: &dyn Fn(u32) -> String| {
            (0..n).map(|i| (i * secs * 1000, (i + 1) * secs * 1000, title(i + 1))).collect::<Vec<_>>()
        };
        let chapters: Vec<(u32, u32, String)> = match self {
            Fixture::Chapters5Mkv | Fixture::Chapters5Mp4 => {
                let titles =
                    ["Intro \\= café", "日本語 / slash: \"q\"", "Émoji \u{1b}[2J🎬", "a/b:c*?", "Outro"];
                even(5, 2, &|i| titles[i as usize - 1].to_owned())
            }
            Fixture::Chapters20Mkv => even(20, 2, &|i| format!("Part {i:02}")),
            Fixture::ChaptersDupTitles => even(3, 2, &|_| "Part".to_owned()),
            Fixture::ChapterZeroLen => {
                vec![(0, 2000, "A".into()), (2500, 2500, "Empty".into()), (3000, 6000, "B".into())]
            }
            Fixture::ChaptersOffsetMp4 => vec![(0, 3000, "One".into()), (3000, 6000, "Two".into())],
            _ => return None,
        };
        let mut meta = String::from(";FFMETADATA1\n");
        for (start, end, title) in chapters {
            meta.push_str(&format!("[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={title}\n"));
        }
        Some(meta)
    }

    /// ffmpeg arguments (before the output path). `{dir}` is replaced with the fixture dir.
    pub(super) fn args(self) -> Vec<&'static str> {
        match self {
            Fixture::Chapters5Mkv => chapter_args("320x240", 10, true, None, "matroska"),
            Fixture::Chapters5Mp4 => chapter_args("320x240", 10, true, None, "mp4"),
            Fixture::Chapters20Mkv => chapter_args("160x120", 40, false, None, "matroska"),
            Fixture::ChaptersDupTitles => chapter_args("160x120", 6, false, None, "matroska"),
            Fixture::ChapterZeroLen => chapter_args("160x120", 6, false, None, "matroska"),
            Fixture::ChaptersOffsetMp4 => chapter_args("320x240", 6, true, Some("0.5"), "mp4"),
            Fixture::Tc2997Df => timecode_args("30000/1001", 75, "01:00:00;00", "mp4"),
            Fixture::Tc25Ndf => timecode_args("25", 15, "01:00:00:00", "matroska"),
            Fixture::RateMatrix(r, c) => rate_matrix_args(r, c),
            Fixture::BarsOffsetTs => {
                let mut a = bars_args(Rate::R2997, 6, &[]);
                a.extend(["-output_ts_offset", "3600", "-f", "mpegts"]);
                a
            }
            Fixture::Bars2997Df => {
                let mut a = bars_args(Rate::R2997, 62, &["-timecode", "01:00:00;00"]);
                a.extend(["-f", "mp4"]);
                a
            }
            Fixture::FitBusy => fit_args(30, Some(2)),
            Fixture::FitNoAudio => fit_args(30, None),
            Fixture::FitSurround => fit_args(10, Some(6)),
            Fixture::FitShort => fit_args(2, Some(2)),
            Fixture::FitUhd => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=3840x2160:rate=30:duration=2",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=2",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "23",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-ac",
                "2",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::FitNtsc => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30000/1001:duration=12",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=12",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-ac",
                "2",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::Gop50Mp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=60",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=60",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-g",
                "50",
                "-keyint_min",
                "50",
                "-sc_threshold",
                "0",
                "-bf",
                "2",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-b:a",
                "96k",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::Hd60Mp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1920x1080:rate=30:duration=60",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=60",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "60",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::MultiMkv => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=20",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=20",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=880:duration=20",
                "-i",
                "{dir}/subs.srt",
                "-map",
                "0",
                "-map",
                "1",
                "-map",
                "2",
                "-map",
                "3",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-g",
                "50",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-c:s",
                "srt",
                "-shortest",
                "-f",
                "matroska",
            ],
            Fixture::SmallWebm => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=10",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=10",
                "-c:v",
                "libvpx-vp9",
                "-deadline",
                "realtime",
                "-cpu-used",
                "8",
                "-b:v",
                "300k",
                "-g",
                "50",
                "-c:a",
                "libopus",
                "-shortest",
                "-f",
                "webm",
            ],
            Fixture::NoAudioMp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=10",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-g",
                "50",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::VfrMp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=30:duration=20",
                "-vf",
                "select='not(mod(n\\,3))+lt(t\\,5)'",
                "-fps_mode",
                "vfr",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-g",
                "40",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::OffsetTs => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=20",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=20",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-g",
                "50",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-output_ts_offset",
                "10",
                "-f",
                "mpegts",
            ],
            Fixture::CoverArtM4a => vec![
                "-f",
                "lavfi",
                "-i",
                "sine=duration=5",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:size=64x64:duration=1",
                "-map",
                "0",
                "-map",
                "1",
                "-frames:v",
                "1",
                "-c:a",
                "aac",
                "-c:v",
                "mjpeg",
                "-disposition:v",
                "attached_pic",
                "-f",
                "mp4",
            ],
            Fixture::PhotoMp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:size=64x64",
                "-frames:v",
                "1",
                "-c:v",
                "mjpeg",
                "-f",
                "image2",
            ],
            Fixture::MislabelledTs => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=30",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=30",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-g",
                "50",
                "-keyint_min",
                "50",
                "-sc_threshold",
                "0",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mpegts",
            ],
            Fixture::OddDimsMp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=321x241:rate=25:duration=10",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv444p",
                "-f",
                "mp4",
            ],
            Fixture::FakeMp4 => vec![],
            Fixture::CleanPortrait => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1080x1920:rate=30:duration=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=10",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "10",
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::DegradedPortrait => vec![
                "-i",
                "{src}",
                "-vf",
                "scale=480:854:flags=bicubic",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "35",
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
                "-c:a",
                "copy",
                "-f",
                "mp4",
            ],
            Fixture::DegradedPortrait360 => vec![
                "-i",
                "{src}",
                "-vf",
                "scale=360:640:flags=bicubic",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "35",
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
                "-c:a",
                "copy",
                "-f",
                "mp4",
            ],
            Fixture::Portrait480Long => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=480x854:rate=30:duration=60",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=60",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "28",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::ChaptersMp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=10",
                "-i",
                "{dir}/chapters.txt",
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map_metadata",
                "2",
                "-map_chapters",
                "2",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::MovingMarker => vec![
                "-f",
                "lavfi",
                "-i",
                "color=c=gray:size=1280x720:rate=30:duration=6",
                "-f",
                "lavfi",
                "-i",
                "color=c=0xFF00FF:size=80x80:rate=30:duration=10",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x406080:size=1280x720:rate=30:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=10",
                "-filter_complex",
                "[1:v]split[m1][m2];[0:v][m1]overlay=x=100+150*t:y=320:eof_action=pass[s1];[2:v][m2]overlay=x=1000:y=320:eof_action=pass[s2];[s1][s2]concat=n=2:v=1:a=0[v]",
                "-map",
                "[v]",
                "-map",
                "3:a",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::FarMarkers => vec![
                "-f",
                "lavfi",
                "-i",
                "color=c=gray:size=1280x720:rate=30:duration=6",
                "-f",
                "lavfi",
                "-i",
                "color=c=0xFF00FF:size=80x80:rate=30:duration=6",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=6",
                "-filter_complex",
                "[1:v]split[m1][m2];[0:v][m1]overlay=x=100:y=320[a];[a][m2]overlay=x=1100:y=320[v]",
                "-map",
                "[v]",
                "-map",
                "2:a",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::Rotated90 => {
                vec!["-display_rotation:v:0", "90", "-i", "{src}", "-map", "0", "-c", "copy", "-f", "mp4"]
            }
            Fixture::Anamorphic => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=720x576:rate=25:duration=5",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=5",
                "-vf",
                "setsar=64/45",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::Interlaced => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=720x576:rate=25:duration=5",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=5",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-flags",
                "+ildct+ilme",
                "-field_order",
                "tt",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::HdrTagged => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=25:duration=3",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=3",
                "-c:v",
                "libx265",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p10le",
                "-color_primaries",
                "bt2020",
                "-color_trc",
                "smpte2084",
                "-colorspace",
                "bt2020nc",
                "-color_range",
                "tv",
                "-x265-params",
                "colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:log-level=error",
                "-tag:v",
                "hvc1",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::TinySource => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=3",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=3",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::HighFps120 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=120:duration=5",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=5",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            // Tagged and converted as BT.709, like HD camera footage: the GIF quality test
            // (SC-005) must not depend on which matrix an untagged source is assumed to use.
            Fixture::Land6 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720:rate=30:duration=6,scale=out_color_matrix=bt709:out_range=tv",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=6",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-colorspace",
                "bt709",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-color_range",
                "tv",
                "-c:a",
                "aac",
                "-shortest",
                "-f",
                "mp4",
            ],
            Fixture::Busy10 => vec![
                "-f",
                "lavfi",
                "-i",
                "mandelbrot=size=1280x720:rate=30,trim=duration=10",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::FlatUi => vec![
                "-f",
                "lavfi",
                "-i",
                "color=white:size=1280x720:rate=30:duration=6,drawgrid=w=64:h=64:t=2:c=gray,\
                 drawbox=x='mod(t*200\\,1100)':y=300:w=120:h=60:color=blue:t=fill",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::Static6 => vec![
                "-f",
                "lavfi",
                "-i",
                "color=0x406080:size=1280x720:rate=30:duration=6,\
                 drawbox=x='100+t*50':y=200:w=8:h=8:color=yellow:t=fill",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::Alpha => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=480x270:rate=30:duration=3,format=yuva420p,pad=640:360:80:45:color=red@0",
                "-c:v",
                "ffv1",
                "-f",
                "matroska",
            ],
            Fixture::Narrow => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=30:duration=4",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::HiddenBusy10 => vec![
                "-f",
                "lavfi",
                "-i",
                "color=0x406080:size=1280x720:rate=30:duration=10",
                "-f",
                "lavfi",
                "-i",
                "mandelbrot=size=1280x720:rate=30,trim=duration=10",
                "-filter_complex",
                "[0:v][1:v]overlay=enable='between(t,1.6,4.4)+between(t,5.6,8.4)'[v]",
                "-map",
                "[v]",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
            Fixture::SmartMp4 => smart_args("1280x720", 30, "veryfast", "bframes=3", true),
            Fixture::SmartMov => vec!["-i", "{src}", "-map", "0", "-c", "copy", "-f", "mov"],
            Fixture::SmartMkv => vec!["-i", "{src}", "-map", "0", "-c", "copy", "-f", "matroska"],
            Fixture::SmartTs => vec!["-i", "{src}", "-map", "0", "-c", "copy", "-f", "mpegts"],
            Fixture::SmartBaseline => {
                let mut a = smart_args("1280x720", 20, "veryfast", "bframes=0", false);
                a.splice(a.len() - 2..a.len() - 2, ["-profile:v", "baseline"]);
                a
            }
            Fixture::SmartHd60 => smart_args("1920x1080", 75, "veryfast", "bframes=3", true),
            // One thread: x264's frame-type decisions (and so where it puts leading pictures)
            // depend on the thread count, and this fixture's open GOPs must not vary by machine.
            Fixture::OpenGop => {
                smart_args("1280x720", 10, "veryfast", "bframes=3:open-gop=1:threads=1", false)
            }
            Fixture::OtherEncoder => smart_args("1280x720", 20, "slow", "ref=4:bframes=5", true),
            Fixture::High10 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=25:duration=6",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p10le",
                "-profile:v",
                "high10",
                "-f",
                "mp4",
            ],
            Fixture::HevcMp4 => vec![
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=25:duration=6",
                "-c:v",
                "libx265",
                "-preset",
                "ultrafast",
                "-x265-params",
                "log-level=error",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "mp4",
            ],
        }
    }
}

/// Arguments for the smart cut fixtures (feature 004): testsrc2 at 25 fps with 2 s closed GOPs
/// (`keyint=50`, no scene cuts) and the given x264 options, optionally with a sine track, as mp4.
pub(super) fn smart_args(
    size: &str,
    secs: u32,
    preset: &'static str,
    x264: &str,
    audio: bool,
) -> Vec<&'static str> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut a = vec!["-f", "lavfi", "-i", leak(format!("testsrc2=size={size}:rate=25:duration={secs}"))];
    if audio {
        a.extend(["-f", "lavfi", "-i", leak(format!("sine=frequency=440:duration={secs}"))]);
    }
    a.extend([
        "-c:v",
        "libx264",
        "-preset",
        preset,
        "-x264-params",
        leak(format!("keyint=50:min-keyint=50:scenecut=0:{x264}")),
        "-pix_fmt",
        "yuv420p",
    ]);
    if audio {
        a.extend(["-c:a", "aac", "-shortest"]);
    }
    a.extend(["-f", "mp4"]);
    a
}

/// Arguments for the 006 chapter fixtures: testsrc2 at 25 fps (2 s GOPs), optionally with a sine
/// track and the video delayed by `video_offset` seconds, with the chapters of
/// [`Fixture::metadata`] (`{meta}`), in `format`.
pub(super) fn chapter_args(
    size: &str,
    secs: u32,
    audio: bool,
    video_offset: Option<&'static str>,
    format: &'static str,
) -> Vec<&'static str> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut a = Vec::new();
    a.extend(["-f", "lavfi", "-i", leak(format!("testsrc2=size={size}:rate=25:duration={secs}"))]);
    if audio {
        a.extend(["-f", "lavfi", "-i", leak(format!("sine=frequency=440:duration={secs}"))]);
    }
    let meta = if audio { "2" } else { "1" };
    a.extend(["-i", "{meta}", "-map", "0:v"]);
    if audio {
        a.extend(["-map", "1:a"]);
    }
    a.extend(["-map_metadata", meta, "-map_chapters", meta]);
    // The video starts late. A filter, not `-itsoffset`: ffmpeg 6.1 ignores that on lavfi inputs.
    if let Some(off) = video_offset {
        a.extend(["-vf", leak(format!("setpts=PTS+{off}/TB"))]);
    }
    a.extend(["-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-pix_fmt", "yuv420p"]);
    if audio {
        a.extend(["-c:a", "aac"]);
    }
    a.extend(["-f", format]);
    a
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// The frame rates of the SC-001 matrix (feature 006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rate {
    R23976,
    R24,
    R25,
    R2997,
    R30,
    R50,
    R5994,
    R60,
}

impl Rate {
    pub const ALL: [Rate; 8] =
        [Rate::R23976, Rate::R24, Rate::R25, Rate::R2997, Rate::R30, Rate::R50, Rate::R5994, Rate::R60];

    /// The rate as a fraction (numerator, denominator).
    pub fn fraction(self) -> (u32, u32) {
        match self {
            Rate::R23976 => (24000, 1001),
            Rate::R24 => (24, 1),
            Rate::R25 => (25, 1),
            Rate::R2997 => (30000, 1001),
            Rate::R30 => (30, 1),
            Rate::R50 => (50, 1),
            Rate::R5994 => (60000, 1001),
            Rate::R60 => (60, 1),
        }
    }

    fn id(self) -> String {
        let (n, d) = self.fraction();
        if d == 1 { n.to_string() } else { format!("{n}-{d}") }
    }
}

/// The containers of the SC-001 matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Container {
    Mkv,
    Mp4,
}

impl Container {
    pub const ALL: [Container; 2] = [Container::Mkv, Container::Mp4];

    fn ext(self) -> &'static str {
        match self {
            Container::Mkv => "mkv",
            Container::Mp4 => "mp4",
        }
    }
}

/// The filter that draws each frame's number (`N`) as 16 bars, 20 px wide and 16 rows high,
/// across the top of a 320-px-wide picture: bit `i` (least significant on the left) is luma 235
/// when set, otherwise 16.
pub const FRAME_BARS: &str = "format=yuv420p,geq=lum='if(lt(Y,16),if(mod(floor(N/pow(2,floor(X/20))),2),235,16),p(X,Y))':cb='p(X,Y)':cr='p(X,Y)'";

fn rate_matrix_args(r: Rate, c: Container) -> Vec<&'static str> {
    let mut a = bars_args(r, 6, &[]);
    a.extend([
        "-f",
        match c {
            Container::Mkv => "matroska",
            Container::Mp4 => "mp4",
        },
    ]);
    a
}

/// testsrc2 with [`FRAME_BARS`] at `r` for `secs`, keyframes every 25 frames, sine AAC, and
/// `extra` output options; the caller adds the format.
fn bars_args(r: Rate, secs: u32, extra: &[&'static str]) -> Vec<&'static str> {
    let (n, d) = r.fraction();
    let mut a = vec![
        "-f",
        "lavfi",
        "-i",
        leak(format!("testsrc2=size=320x240:rate={n}/{d}:duration={secs}")),
        "-f",
        "lavfi",
        "-i",
        leak(format!("sine=frequency=440:duration={secs}")),
        "-vf",
        FRAME_BARS,
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-g",
        "25",
        "-keyint_min",
        "25",
        "-sc_threshold",
        "0",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
    ];
    a.extend(extra);
    a
}

/// A small video at `rate` with a start timecode, in `format`.
fn timecode_args(rate: &str, secs: u32, timecode: &'static str, format: &'static str) -> Vec<&'static str> {
    vec![
        "-f",
        "lavfi",
        "-i",
        leak(format!("testsrc2=size=160x120:rate={rate}:duration={secs}")),
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-g",
        "30",
        "-pix_fmt",
        "yuv420p",
        "-timecode",
        timecode,
        "-f",
        format,
    ]
}

/// ffmetadata for `ChaptersMp4`: a title and two chapters.
pub(super) const CHAPTERS: &str = ";FFMETADATA1\ntitle=rmedia chapters fixture\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=4000\ntitle=Intro\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=4000\nEND=10000\ntitle=Main\n";

pub(super) const SRT: &str =
    "1\n00:00:01,000 --> 00:00:04,000\nHello\n\n2\n00:00:10,000 --> 00:00:14,000\nWorld\n";

/// Arguments for the fit fixtures (feature 005): busy 1080p30 H.264 (testsrc2 with temporal
/// noise, so a size budget really binds), with an AAC track of `channels` channels, as mp4.
pub(super) fn fit_args(secs: u32, channels: Option<u32>) -> Vec<&'static str> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut a = vec![
        "-f",
        "lavfi",
        "-i",
        leak(format!("testsrc2=size=1920x1080:rate=30:duration={secs},noise=alls=12:allf=t+u")),
    ];
    if channels.is_some() {
        a.extend(["-f", "lavfi", "-i", leak(format!("sine=frequency=440:duration={secs}"))]);
    }
    a.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-g", "60", "-pix_fmt", "yuv420p"]);
    if let Some(c) = channels {
        a.extend(["-c:a", "aac", "-b:a", "192k", "-ac", leak(c.to_string()), "-shortest"]);
    }
    a.extend(["-f", "mp4"]);
    a
}
