//! Media inspection via ffprobe.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};
use crate::exec::process::run_capture;
use crate::time::Ts;
use crate::tools::Tools;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub enum StreamKind {
    Video,
    Audio,
    Subtitle,
    Data,
    Attachment,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct StreamInfo {
    /// Index within the input file (for `-map 0:<index>`).
    pub index: u32,
    pub kind: StreamKind,
    pub codec: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub height: Option<u32>,
    /// Average frame rate as (num, den).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub frame_rate: Option<(u32, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub pix_fmt: Option<String>,
    /// Cover art / thumbnail pseudo-video stream.
    pub is_attached_pic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub start_time: Option<Ts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub duration: Option<Ts>,
    /// Container codec tag, e.g. `hvc1` or `avc1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub codec_tag: Option<String>,
    /// Audio channels (a fit downmixes more than 2, feature 005). Not in the JSON output.
    #[serde(skip)]
    #[cfg_attr(feature = "ts", ts(skip))]
    pub channels: Option<u32>,
    /// Display-matrix rotation in degrees (players rotate by this before showing the picture).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub rotation: Option<i32>,
    /// Sample (pixel) aspect ratio as (num, den).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub sar: Option<(u32, u32)>,
    /// `progressive`, `tt`, `bb`, `tb` or `bt`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub field_order: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub color_space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub color_primaries: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub color_transfer: Option<String>,
    /// `tv` (limited) or `pc` (full).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub color_range: Option<String>,
    /// The lowest frame rate all timestamps can be represented in (`r_frame_rate`), as
    /// (num, den). It differs from `frame_rate` (the average) on variable-rate sources.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub r_frame_rate: Option<(u32, u32)>,
    /// The frame count the container states (absent for GIF, MKV and others).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub nb_frames: Option<u64>,
    /// The stream's time base as (num, den); a GIF's is 1/100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub time_base: Option<(u32, u32)>,
    /// The pixel format has an alpha plane (feature 003 flattens it, research R15).
    pub has_alpha: bool,
    /// The codec profile as ffprobe names it (`High`, `Constrained Baseline`, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub profile: Option<String>,
    /// The codec level as ffprobe reports it (H.264: 31 = level 3.1).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub level: Option<i32>,
    /// Frames of reordering delay (0: no B-frames).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub has_b_frames: Option<u32>,
}

impl StreamInfo {
    /// The size a player shows: coded size with the pixel aspect applied (width scaled), then
    /// rotated, rounded to even numbers. `None` when the coded size is unknown.
    pub fn display_size(&self) -> Option<(u32, u32)> {
        let (w, h) = (self.width?, self.height?);
        let (num, den) = self.sar.filter(|(n, d)| *n > 0 && *d > 0).unwrap_or((1, 1));
        let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
        let (w, h) = (even(f64::from(w) * f64::from(num) / f64::from(den)), even(f64::from(h)));
        let quarter_turn = self.rotation.is_some_and(|r| r.rem_euclid(180) == 90);
        Some(if quarter_turn { (h, w) } else { (w, h) })
    }

    /// PQ (HDR10) or HLG transfer.
    pub fn is_hdr(&self) -> bool {
        matches!(self.color_transfer.as_deref(), Some("smpte2084" | "arib-std-b67"))
    }

    /// Variable frame rate: the average and the base rate differ by more than 1 %.
    pub fn is_vfr(&self) -> bool {
        let rate =
            |r: Option<(u32, u32)>| r.filter(|(_, d)| *d > 0).map(|(n, d)| f64::from(n) / f64::from(d));
        match (rate(self.frame_rate), rate(self.r_frame_rate)) {
            (Some(avg), Some(base)) if avg > 0.0 && base > 0.0 => (avg / base - 1.0).abs() > 0.01,
            _ => false,
        }
    }

    /// Interlaced field order (any order but `progressive`/unknown).
    pub fn is_interlaced(&self) -> bool {
        matches!(self.field_order.as_deref(), Some("tt" | "bb" | "tb" | "bt"))
    }

    pub fn is_real_video(&self) -> bool {
        self.kind == StreamKind::Video && !self.is_attached_pic
    }

    /// Text subtitles can be converted between formats; bitmap subtitles cannot.
    pub fn is_text_subtitle(&self) -> bool {
        self.kind == StreamKind::Subtitle
            && matches!(
                self.codec.as_str(),
                "subrip" | "srt" | "ass" | "ssa" | "mov_text" | "webvtt" | "text" | "microdvd"
            )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MediaInfo {
    #[serde(serialize_with = "crate::pathser::path")]
    pub path: PathBuf,
    pub size: u64,
    /// Lower-case file extension (empty if none).
    pub container: String,
    pub format_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub duration: Option<Ts>,
    /// Container start time (earliest stream). User time 0 is `zero_point()`.
    pub start_time: Ts,
    pub streams: Vec<StreamInfo>,
    /// Embedded chapters in file order, on the container timeline (feature 006, research R6).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<Chapter>>", optional))]
    pub chapters: Vec<Chapter>,
    /// The start-timecode tag as written: the video stream's, then the container's, then a
    /// `tmcd` data stream's (research R2). Checked only when a timecode is used.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub timecode_tag: Option<String>,
}

/// An embedded chapter (feature 006). Times are exact (from ffprobe's integer `start`/`end` and
/// the chapter's time base) and on the container timeline, not yet shifted by `zero_point()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Chapter {
    /// 1-based, in file order.
    pub number: u32,
    pub start: Ts,
    pub end: Ts,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub title: Option<String>,
}

impl MediaInfo {
    /// A video is a file with at least one real (non cover-art) video stream.
    pub fn is_video(&self) -> bool {
        self.streams.iter().any(StreamInfo::is_real_video)
    }

    pub fn first_video(&self) -> Option<&StreamInfo> {
        self.streams.iter().find(|s| s.is_real_video())
    }

    /// True when ffprobe's demuxer is index-based (MP4/MOV family, Matroska/WebM), where demuxer
    /// seeking is exact. Based on the detected format, not the file extension.
    pub fn has_indexed_seeking(&self) -> bool {
        self.format_name.split(',').any(|f| matches!(f.trim(), "mov" | "mp4" | "matroska" | "webm"))
    }

    /// Absolute timestamp that user time 0 refers to: the first video frame, as in ffmpeg's
    /// own `-ss`/filter timeline (falls back to the container start).
    pub fn zero_point(&self) -> Ts {
        self.first_video().and_then(|v| v.start_time).unwrap_or(self.start_time)
    }

    /// Duration of one frame of the first video stream, if the rate is known.
    pub fn frame_duration(&self) -> Option<Ts> {
        let (num, den) = self.first_video()?.frame_rate?;
        (num > 0).then(|| Ts::from_micros(den as i64 * 1_000_000 / num as i64))
    }
}

/// Runs ffprobe on `path`.
pub async fn probe(tools: &Tools, path: &Path, cancel: &CancellationToken) -> Result<MediaInfo> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::SourceMissing(path.to_path_buf()),
        _ => Error::ProbeFailed { path: path.to_path_buf(), message: e.to_string() },
    })?;
    let args: Vec<OsString> = vec![
        "-v".into(),
        "error".into(),
        "-protocol_whitelist".into(),
        INPUT_PROTOCOLS.into(),
        "-print_format".into(),
        "json".into(),
        "-show_format".into(),
        "-show_streams".into(),
        "-show_chapters".into(),
        file_arg(path),
    ];
    let out = with_timeout(run_capture(&tools.ffprobe.path, &args, cancel), path).await?;
    if !out.status.success() {
        return Err(Error::ProbeFailed {
            path: path.to_path_buf(),
            message: first_line_or(&out.stderr_tail, "ffprobe could not read the file"),
        });
    }
    let json = String::from_utf8_lossy(&out.stdout);
    parse_probe_json(path, meta.len(), &json)
}

/// Probing reads headers only; a file that takes longer is treated as unreadable.
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

async fn with_timeout<T>(fut: impl std::future::Future<Output = Result<T>>, path: &Path) -> Result<T> {
    // Dropping the future kills the child (kill-on-drop).
    tokio::time::timeout(PROBE_TIMEOUT, fut).await.unwrap_or_else(|_| {
        Err(Error::ProbeFailed { path: path.to_path_buf(), message: "ffprobe timed out".into() })
    })
}

/// Builds `MediaInfo` from ffprobe JSON (pure; used by tests with committed JSON).
pub fn parse_probe_json(path: &Path, size: u64, json: &str) -> Result<MediaInfo> {
    let raw: RawProbe = serde_json::from_str(json).map_err(|e| Error::ProbeFailed {
        path: path.to_path_buf(),
        message: format!("unexpected ffprobe output: {e}"),
    })?;
    let format = raw
        .format
        .ok_or_else(|| Error::ProbeFailed { path: path.to_path_buf(), message: "not a media file".into() })?;
    let timecode_tag = timecode_tag(&raw.streams, &format);
    let chapters = raw
        .chapters
        .iter()
        // Numbered in file order before unreadable chapters are dropped, so `--chapters-select`
        // and `{index}` keep matching the file.
        .zip(1..)
        .filter_map(|(c, number)| c.times().map(|(start, end, title)| Chapter { number, start, end, title }))
        .collect();
    let streams = raw
        .streams
        .into_iter()
        .map(|s| StreamInfo {
            index: s.index,
            kind: match s.codec_type.as_deref() {
                Some("video") => StreamKind::Video,
                Some("audio") => StreamKind::Audio,
                Some("subtitle") => StreamKind::Subtitle,
                Some("data") => StreamKind::Data,
                Some("attachment") => StreamKind::Attachment,
                _ => StreamKind::Unknown,
            },
            codec: s.codec_name.unwrap_or_default(),
            width: s.width,
            height: s.height,
            frame_rate: s.avg_frame_rate.as_deref().and_then(parse_rational),
            has_alpha: s.pix_fmt.as_deref().is_some_and(has_alpha_plane),
            pix_fmt: s.pix_fmt,
            is_attached_pic: s.disposition.is_some_and(|d| d.attached_pic == 1),
            language: s.tags.as_ref().and_then(|t| t.get("language")).map(str::to_owned),
            start_time: s.start_time.as_deref().and_then(parse_secs),
            // Matroska/WebM streams have no duration field; ffmpeg writes a DURATION tag instead.
            duration: s
                .duration
                .as_deref()
                .and_then(parse_secs)
                .or_else(|| s.tags.as_ref().and_then(|t| t.get("DURATION")).and_then(parse_clock_tag)),
            codec_tag: s.codec_tag_string.filter(|t| !t.is_empty() && !t.starts_with('[')),
            channels: s.channels.filter(|c| *c > 0),
            rotation: s
                .side_data_list
                .iter()
                .flatten()
                .find_map(|d| d.rotation)
                .map(|r| r.round() as i32)
                .filter(|r| r.rem_euclid(360) != 0),
            sar: s.sample_aspect_ratio.as_deref().and_then(parse_ratio),
            field_order: s.field_order.filter(|f| f != "unknown"),
            color_space: known(s.color_space),
            color_primaries: known(s.color_primaries),
            color_transfer: known(s.color_transfer),
            color_range: known(s.color_range),
            r_frame_rate: s.r_frame_rate.as_deref().and_then(parse_rational),
            nb_frames: s.nb_frames.as_deref().and_then(|n| n.parse().ok()).filter(|n| *n > 0),
            time_base: s.time_base.as_deref().and_then(parse_rational),
            profile: s.profile.filter(|p| !p.is_empty() && p != "unknown"),
            level: s.level.filter(|l| *l > 0),
            has_b_frames: s.has_b_frames,
        })
        .collect();
    Ok(MediaInfo {
        path: path.to_path_buf(),
        size,
        container: path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default(),
        format_name: format.format_name.unwrap_or_default(),
        duration: format.duration.as_deref().and_then(parse_secs),
        start_time: format.start_time.as_deref().and_then(parse_secs).unwrap_or(Ts::ZERO),
        streams,
        chapters,
        timecode_tag,
    })
}

/// Finds the last keyframe at or before user time `t` in the first video stream by scanning
/// packets in a window before `t`. Demuxer seeking is not used to decide (it is imprecise for
/// MPEG-TS/PS), so the result is exact for every container. Returns user time.
pub async fn keyframe_at_or_before(
    tools: &Tools,
    media: &MediaInfo,
    t: Ts,
    cancel: &CancellationToken,
) -> Result<Option<Keyframe>> {
    let Some(video) = media.first_video() else { return Ok(None) };
    let zero = media.zero_point();
    let target = t + zero;
    for window in [Ts::from_micros(12_000_000), Ts::from_micros(65_000_000)] {
        let from = target.saturating_sub(window);
        let args: Vec<OsString> = vec![
            "-v".into(),
            "error".into(),
            "-protocol_whitelist".into(),
            INPUT_PROTOCOLS.into(),
            "-select_streams".into(),
            format!("{}", video.index).into(),
            "-read_intervals".into(),
            format!("{}%{}", from.ffmpeg(), (target + Ts::from_micros(1)).ffmpeg()).into(),
            "-show_entries".into(),
            "packet=pts_time,flags".into(),
            "-of".into(),
            "json".into(),
            file_arg(&media.path),
        ];
        let out = with_timeout(run_capture(&tools.ffprobe.path, &args, cancel), &media.path).await?;
        if !out.status.success() {
            return Ok(None);
        }
        if let Some((at, previous)) = last_keyframe_at_or_before(&out.stdout, target) {
            return Ok(Some(Keyframe {
                at: at.saturating_sub(zero),
                previous: previous.map(|p| p.saturating_sub(zero)),
            }));
        }
        if from == Ts::ZERO {
            break;
        }
    }
    Ok(None)
}

/// A keyframe position (user time) and the keyframe before it, if seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyframe {
    pub at: Ts,
    pub previous: Option<Ts>,
}

/// From ffprobe packet JSON: the greatest keyframe pts ≤ `target` (absolute) and the one before.
fn last_keyframe_at_or_before(json: &[u8], target: Ts) -> Option<(Ts, Option<Ts>)> {
    #[derive(Deserialize)]
    struct Packets {
        #[serde(default)]
        packets: Vec<Packet>,
    }
    #[derive(Deserialize)]
    struct Packet {
        pts_time: Option<String>,
        flags: Option<String>,
    }
    let parsed: Packets = serde_json::from_slice(json).ok()?;
    let mut keys: Vec<Ts> = parsed
        .packets
        .iter()
        .filter(|p| p.flags.as_deref().is_some_and(|f| f.starts_with('K')))
        .filter_map(|p| p.pts_time.as_deref().and_then(parse_secs))
        .filter(|pts| *pts <= target)
        .collect();
    keys.sort();
    keys.dedup();
    let at = keys.pop()?;
    Some((at, keys.pop()))
}

/// Inputs may only be read from local files: playlists (HLS, concat, SDP) that reference network
/// URLs cannot make ffmpeg/ffprobe fetch anything.
pub const INPUT_PROTOCOLS: &str = "file,pipe";

/// A playlist or stream description (`.m3u8`, `.m3u`, `.ffconcat`, `.sdp`): FFmpeg would follow
/// it to other files, so it is never read as a source.
pub fn is_playlist(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "m3u8" | "m3u" | "ffconcat" | "sdp")
}

/// Paths are passed with the `file:` protocol so names like `-x.mp4` or `a:b.mp4` are never
/// interpreted as options or protocols.
pub fn file_arg(path: &Path) -> OsString {
    let mut s = OsString::from("file:");
    s.push(path.as_os_str());
    s
}

fn parse_secs(v: &str) -> Option<Ts> {
    let f: f64 = v.parse().ok()?;
    (f.is_finite() && f >= 0.0).then(|| Ts::from_secs_f64(f))
}

/// `64:45` → (64, 45); `0:1` (unknown) → None.
fn parse_ratio(v: &str) -> Option<(u32, u32)> {
    let (n, d) = v.split_once(':')?;
    let (n, d) = (n.parse().ok()?, d.parse().ok()?);
    (n > 0 && d > 0).then_some((n, d))
}

/// ffprobe reports untagged colour properties as absent or `unknown`.
fn known(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty() && s != "unknown")
}

/// Pixel formats with an alpha plane: `yuva*`, `rgba*`/`bgra`/`argb`/`abgr`, `gbrap*`, `ya*`,
/// `ayuv*` (FFmpeg's names).
fn has_alpha_plane(pix_fmt: &str) -> bool {
    ["yuva", "rgba", "bgra", "argb", "abgr", "gbrap", "ya8", "ya16", "ayuv"]
        .iter()
        .any(|p| pix_fmt.starts_with(p))
}

fn parse_rational(v: &str) -> Option<(u32, u32)> {
    let (n, d) = v.split_once('/')?;
    let (n, d) = (n.parse().ok()?, d.parse().ok()?);
    (n > 0 && d > 0).then_some((n, d))
}

fn first_line_or(text: &str, fallback: &str) -> String {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_owned())
        .unwrap_or_else(|| fallback.to_owned())
}

#[derive(Deserialize)]
struct RawProbe {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
    #[serde(default)]
    chapters: Vec<RawChapter>,
}

/// A chapter as ffprobe prints it. `start`/`end` are integers on `time_base`; ids (Matroska
/// UIDs can exceed `i64`) and the rounded `start_time`/`end_time` are not used.
#[derive(Deserialize)]
struct RawChapter {
    time_base: Option<String>,
    start: Option<serde_json::Value>,
    end: Option<serde_json::Value>,
    tags: Option<RawTags>,
}

impl RawChapter {
    /// Exact start and end (saturating, never negative) and the title, or `None` when the
    /// times can't be read.
    fn times(&self) -> Option<(Ts, Ts, Option<String>)> {
        let (num, den) = self.time_base.as_deref().and_then(parse_rational)?;
        let at = |v: &serde_json::Value| -> Option<Ts> {
            let ticks = v.as_i64().map(i128::from).or_else(|| v.as_u64().map(i128::from))?;
            let us = ticks.checked_mul(i128::from(num))?.checked_mul(1_000_000)? / i128::from(den).max(1);
            Some(Ts::from_micros(us.clamp(0, i128::from(i64::MAX)) as i64))
        };
        let (start, end) = (at(self.start.as_ref()?)?, at(self.end.as_ref()?)?);
        let title = self.tags.as_ref().and_then(|t| t.get_ignore_case("title")).map(str::to_owned);
        Some((start, end, title))
    }
}

/// The start-timecode tag (research R2): the first real video stream's, then the container's,
/// then a `tmcd` data stream's; keys matched without regard to case.
fn timecode_tag(streams: &[RawStream], format: &RawFormat) -> Option<String> {
    let tag = |t: &Option<RawTags>| t.as_ref().and_then(|t| t.get_ignore_case("timecode")).map(str::to_owned);
    let video = streams.iter().find(|s| {
        s.codec_type.as_deref() == Some("video") && s.disposition.as_ref().is_none_or(|d| d.attached_pic != 1)
    });
    video.and_then(|v| tag(&v.tags)).or_else(|| tag(&format.tags)).or_else(|| {
        streams.iter().filter(|s| s.codec_tag_string.as_deref() == Some("tmcd")).find_map(|s| tag(&s.tags))
    })
}

#[derive(Deserialize)]
struct RawStream {
    index: u32,
    channels: Option<u32>,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    nb_frames: Option<String>,
    time_base: Option<String>,
    pix_fmt: Option<String>,
    start_time: Option<String>,
    duration: Option<String>,
    disposition: Option<RawDisposition>,
    tags: Option<RawTags>,
    codec_tag_string: Option<String>,
    sample_aspect_ratio: Option<String>,
    field_order: Option<String>,
    color_space: Option<String>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    color_range: Option<String>,
    side_data_list: Option<Vec<RawSideData>>,
    profile: Option<String>,
    level: Option<i32>,
    has_b_frames: Option<u32>,
}

#[derive(Deserialize)]
struct RawSideData {
    rotation: Option<f64>,
}

#[derive(Deserialize)]
struct RawDisposition {
    #[serde(default)]
    attached_pic: u8,
}

/// A tag map. ffprobe prints tag values as strings; anything else is ignored, so an odd tag
/// can't make a file unreadable.
#[derive(Deserialize, Default)]
#[serde(transparent)]
struct RawTags(std::collections::BTreeMap<String, serde_json::Value>);

impl RawTags {
    /// The value of `key`, matched exactly.
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(serde_json::Value::as_str)
    }

    /// The value of `key`, matched without regard to ASCII case (Matroska writes `TITLE`,
    /// `TIMECODE`). Empty values count as missing.
    fn get_ignore_case(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(key))
            .find_map(|(_, v)| v.as_str())
            .filter(|v| !v.trim().is_empty())
    }
}

/// `HH:MM:SS.nnnnnnnnn` (Matroska DURATION tag) → Ts.
fn parse_clock_tag(v: &str) -> Option<Ts> {
    let mut parts = v.trim().splitn(3, ':');
    let h: u64 = parts.next()?.parse().ok()?;
    let m: u64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    (s.is_finite() && s >= 0.0).then(|| Ts::from_secs_f64((h * 3600 + m * 60) as f64 + s))
}

#[derive(Deserialize)]
struct RawFormat {
    format_name: Option<String>,
    duration: Option<String>,
    start_time: Option<String>,
    tags: Option<RawTags>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_video(fields: &str) -> StreamInfo {
        let json = format!(
            r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"h264","width":1920,"height":1080{fields}}}],"format":{{"format_name":"mov,mp4"}}}}"#
        );
        parse_probe_json(Path::new("x.mp4"), 1, &json).unwrap().streams.remove(0)
    }

    fn probe_json(json: serde_json::Value) -> MediaInfo {
        parse_probe_json(Path::new("x.mkv"), 1, &json.to_string()).unwrap()
    }

    /// T006 (006, research R6): chapters with exact integer times on each chapter's own time
    /// base, MKV UIDs as ids, case-insensitive title keys, and a missing title.
    #[test]
    fn chapters_are_exact_and_numbered_in_file_order() {
        let m = probe_json(serde_json::json!({
            "streams": [{"index":0,"codec_type":"video","codec_name":"h264"}],
            "format": {"format_name":"matroska,webm"},
            "chapters": [
                {"id": 18446744073709551615u64, "time_base":"1/1000000000", "start":0, "start_time":"0.000000",
                 "end":2500000000i64, "end_time":"2.500000", "tags":{"TITLE":"Intro \\= café"}},
                {"id": 7, "time_base":"1/44100", "start":110250, "end":220500, "tags":{"title":"日本語"}},
                {"id": 8, "time_base":"1/1000", "start":5000, "end":5000},
                {"id": 9, "time_base":"1/1000", "start":"bad", "end":6000},
            ],
        }));
        let got: Vec<_> = m.chapters.iter().map(|c| (c.number, c.start, c.end, c.title.as_deref())).collect();
        let s = Ts::from_secs_f64;
        assert_eq!(
            got,
            vec![
                (1, s(0.0), s(2.5), Some("Intro \\= café")),
                (2, s(2.5), s(5.0), Some("日本語")),
                (3, s(5.0), s(5.0), None),
            ],
            "a chapter whose times can't be read is dropped; numbers stay in file order"
        );
    }

    #[test]
    fn huge_chapter_times_saturate() {
        let m = probe_json(serde_json::json!({
            "streams": [], "format": {"format_name":"matroska,webm"},
            "chapters": [{"id":1, "time_base":"1000000/1", "start":0, "end":9223372036854775807i64}],
        }));
        assert_eq!(m.chapters[0].end, Ts::from_micros(i64::MAX));
        assert!(m.chapters[0].start == Ts::ZERO);
    }

    /// Research R2: the video stream's `timecode` tag first, then the format's (Matroska writes
    /// `TIMECODE`), then a `tmcd` data stream; keys matched without regard to case.
    #[test]
    fn timecode_tag_order_and_case() {
        let video = |tags: serde_json::Value| serde_json::json!({"index":0,"codec_type":"video","codec_name":"h264","tags":tags});
        let tmcd = serde_json::json!({"index":2,"codec_type":"data","codec_tag_string":"tmcd","tags":{"timecode":"03:00:00:00"}});
        let fmt = |tags: serde_json::Value| serde_json::json!({"format_name":"mov,mp4","tags":tags});
        let cases = [
            (
                serde_json::json!({"streams":[video(serde_json::json!({"timecode":"01:00:00;00"})), tmcd.clone()],
                "format":fmt(serde_json::json!({"timecode":"02:00:00:00"}))}),
                Some("01:00:00;00"),
            ),
            (
                serde_json::json!({"streams":[video(serde_json::json!({})), tmcd.clone()],
                "format":fmt(serde_json::json!({"TIMECODE":"02:00:00:00"}))}),
                Some("02:00:00:00"),
            ),
            (
                serde_json::json!({"streams":[video(serde_json::json!({"language":"eng"})), tmcd]})
                    .as_object()
                    .cloned()
                    .map(|mut o| {
                        o.insert("format".into(), fmt(serde_json::json!({})));
                        serde_json::Value::Object(o)
                    })
                    .unwrap(),
                Some("03:00:00:00"),
            ),
            (
                serde_json::json!({"streams":[video(serde_json::json!({}))], "format":fmt(serde_json::json!({}))}),
                None,
            ),
        ];
        for (json, want) in cases {
            assert_eq!(probe_json(json).timecode_tag.as_deref(), want);
        }
    }

    /// Empty chapters and no tag are left out of `info` JSON, as before 006.
    #[test]
    fn empty_chapters_and_tag_are_not_serialized() {
        let m = probe_json(
            serde_json::json!({"streams":[], "format":{"format_name":"mov,mp4","duration":"1.0"}}),
        );
        let v = serde_json::to_value(&m).unwrap();
        assert!(v.get("chapters").is_none() && v.get("timecode_tag").is_none(), "{v}");
    }

    #[test]
    fn display_size_applies_sar_then_rotation() {
        let table: &[(&str, (u32, u32))] = &[
            ("", (1920, 1080)),
            (r#","sample_aspect_ratio":"1:1""#, (1920, 1080)),
            (r#","sample_aspect_ratio":"0:1""#, (1920, 1080)),
            (r#","side_data_list":[{"rotation":-90}]"#, (1080, 1920)),
            (r#","side_data_list":[{"rotation":270}]"#, (1080, 1920)),
            (r#","side_data_list":[{"rotation":180}]"#, (1920, 1080)),
            (r#","sample_aspect_ratio":"4:3""#, (2560, 1080)),
            (r#","sample_aspect_ratio":"3:4","side_data_list":[{"rotation":90}]"#, (1080, 1440)),
        ];
        for (fields, want) in table {
            assert_eq!(one_video(fields).display_size(), Some(*want), "{fields}");
        }
    }

    #[test]
    fn untagged_colour_and_unknown_field_order_are_none() {
        let v = one_video(
            r#","color_space":"unknown","color_transfer":"bt709","field_order":"unknown","codec_tag_string":"[0][0][0][0]""#,
        );
        assert_eq!(v.color_space, None);
        assert_eq!(v.color_transfer.as_deref(), Some("bt709"));
        assert_eq!(v.field_order, None);
        assert_eq!(v.codec_tag, None);
        assert!(!v.is_hdr() && !v.is_interlaced());
        assert!(one_video(r#","color_transfer":"arib-std-b67""#).is_hdr());
        assert!(one_video(r#","field_order":"bb""#).is_interlaced());
        assert!(!one_video(r#","field_order":"progressive""#).is_interlaced());
        assert_eq!(one_video(r#","side_data_list":[{"rotation":0}]"#).rotation, None);
    }

    const SAMPLE: &str = r#"{
      "streams": [
        {"index":0,"codec_type":"video","codec_name":"h264","width":320,"height":240,
         "avg_frame_rate":"25/1","start_time":"0.000000","duration":"60.000000",
         "disposition":{"attached_pic":0}},
        {"index":1,"codec_type":"audio","codec_name":"aac","tags":{"language":"eng"}},
        {"index":2,"codec_type":"video","codec_name":"mjpeg","avg_frame_rate":"0/0",
         "disposition":{"attached_pic":1}},
        {"index":3,"codec_type":"subtitle","codec_name":"subrip"},
        {"index":4,"codec_type":"subtitle","codec_name":"hdmv_pgs_subtitle"},
        {"index":5,"codec_type":"data","codec_name":"bin_data"}
      ],
      "format": {"format_name":"mov,mp4,m4a,3gp,3g2,mj2","duration":"60.023000","start_time":"0.000000"}
    }"#;

    #[test]
    fn parses_streams_and_format() {
        let m = parse_probe_json(Path::new("/v/Clip.MP4"), 10, SAMPLE).unwrap();
        assert_eq!(m.container, "mp4");
        assert_eq!(m.duration, Some(Ts::from_micros(60_023_000)));
        assert!(m.is_video());
        assert_eq!(m.streams[0].frame_rate, Some((25, 1)));
        assert_eq!(m.frame_duration(), Some(Ts::from_micros(40_000)));
        assert!(m.streams[2].is_attached_pic && !m.streams[2].is_real_video());
        assert!(m.streams[3].is_text_subtitle());
        assert!(!m.streams[4].is_text_subtitle());
        assert_eq!(m.streams[1].language.as_deref(), Some("eng"));
        assert_eq!(m.streams[5].kind, StreamKind::Data);
        assert!(m.has_indexed_seeking());
        let ts = r#"{"streams":[],"format":{"format_name":"mpegts"}}"#;
        assert!(!parse_probe_json(Path::new("mislabelled.mp4"), 1, ts).unwrap().has_indexed_seeking());
    }

    #[test]
    fn cover_art_only_is_not_video() {
        let json = r#"{"streams":[{"index":0,"codec_type":"audio","codec_name":"aac"},
            {"index":1,"codec_type":"video","codec_name":"mjpeg","disposition":{"attached_pic":1}}],
            "format":{"format_name":"mov","duration":"3.0"}}"#;
        assert!(!parse_probe_json(Path::new("a.m4a"), 1, json).unwrap().is_video());
    }

    #[test]
    fn matroska_duration_tags() {
        let json = r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","tags":{"DURATION":"00:00:02.280000000"}}],
            "format":{"format_name":"matroska,webm","duration":"4.08"}}"#;
        let m = parse_probe_json(Path::new("a.mkv"), 1, json).unwrap();
        assert_eq!(m.streams[0].duration, Some(Ts::from_micros(2_280_000)));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_probe_json(Path::new("x"), 1, "{}").is_err());
        assert!(parse_probe_json(Path::new("x"), 1, "nope").is_err());
    }

    #[test]
    fn picks_last_keyframe_not_after_target() {
        let json = br#"{"packets":[{"pts_time":"13.4","flags":"K__"},{"pts_time":"14.0","flags":"___"},
            {"pts_time":"15.4","flags":"K__"},{"pts_time":"16.1","flags":"___"},{"pts_time":"17.4","flags":"K__"}]}"#;
        let k = last_keyframe_at_or_before(json, Ts::from_secs_f64(16.377));
        let s = Ts::from_secs_f64;
        assert_eq!(k, Some((s(15.4), Some(s(13.4)))));
        assert_eq!(last_keyframe_at_or_before(json, s(13.0)), None);
        assert_eq!(last_keyframe_at_or_before(json, s(13.4)), Some((s(13.4), None)));
    }

    #[test]
    fn file_arg_prefixes() {
        assert_eq!(file_arg(Path::new("-x.mp4")), OsString::from("file:-x.mp4"));
    }
}
