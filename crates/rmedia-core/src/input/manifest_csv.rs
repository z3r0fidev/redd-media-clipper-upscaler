//! CSV batch manifests (contracts/manifest-csv.md): header required, one row per clip, rows that
//! share an `input` grouped in order of first appearance. Errors are reported by line.

use std::path::{Path, PathBuf};

use crate::gif::timing;
use crate::input::manifest_json::{time_ref_value, time_value};
use crate::plan::{Issue, Severity};
use crate::request::{
    BatchRequest, ClipRequest, CutSource, Mode, Options, Origin, PartialOptions, SourceRequest, StartTimecode,
};
use crate::time::{EndRef, TimeRef, Ts};
use crate::upscale::{MAX_CRF, PartialUpscale};

const COLUMNS: [&str; 40] = [
    "input",
    "start",
    "end",
    "duration",
    "name",
    "mode",
    "output",
    "upscale_preset",
    "upscale_reframe",
    "upscale_tier",
    "upscale_hdr",
    "upscale_motion",
    "upscale_crf",
    "gif_target",
    "gif_format",
    "gif_shape",
    "gif_framing",
    "gif_width",
    "gif_fps",
    "gif_colours",
    "gif_dither",
    "gif_lossy",
    "gif_loop",
    "gif_budget",
    "gif_hard_limit",
    "gif_allow_trim",
    "gif_engine",
    "gif_optimise",
    "gif_strict_engine",
    "smart_fallback",
    "fit",
    "fit_max_size",
    "fit_max_length",
    "fit_allow_trim",
    "start_timecode",
    "chapters",
    "cut_list",
    "cut_list_kind",
    "edl_source",
    "from",
];

/// Columns a plain 001 manifest has; the `upscale_*` and `gif_*` ones are written only when
/// needed.
const CLIP_COLUMNS: usize = 7;
/// Where the `gif_*` columns start (after the six `upscale_*` ones).
const GIF_COLUMNS: usize = CLIP_COLUMNS + 6;
/// Where the `gif_*` columns end (`smart_fallback`, feature 004, follows them).
const GIF_END: usize = GIF_COLUMNS + 16;
/// Where the `fit*` columns start (feature 005, after `smart_fallback`).
const FIT_COLUMNS: usize = GIF_END + 1;
/// `start_timecode` (feature 006): per video, after the `fit*` columns.
const TC_COLUMN: usize = FIT_COLUMNS + 4;
/// `chapters`, `cut_list`, `cut_list_kind`, `edl_source` (feature 006), then `from`.
const CUT_COLUMNS: usize = TC_COLUMN + 1;
const FROM_COLUMN: usize = CUT_COLUMNS + 4;
const _: () = assert!(FROM_COLUMN + 1 == COLUMNS.len());
/// `mode`'s place among the clip columns.
const MODE_COLUMN: usize = 5;

/// Reads and parses a CSV manifest; any cut list it names is read.
pub fn load(path: &Path, cli: &Options) -> Result<BatchRequest, Vec<Issue>> {
    load_with(path, cli, &super::any_cut_list)
}

/// [`load`], reading only the cut lists `policy` allows.
pub fn load_with(
    path: &Path,
    cli: &Options,
    policy: super::CutListPolicy,
) -> Result<BatchRequest, Vec<Issue>> {
    match super::read_capped(path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => parse_with(path, &text, cli, policy),
            Err(e) => Err(vec![issue(
                path,
                crate::input::cliplist::utf8_error_line(e.as_bytes(), &e),
                "not valid UTF-8 text".into(),
            )]),
        },
        Err(e) => Err(vec![issue(path, 0, format!("cannot read manifest: {e}"))]),
    }
}

pub fn parse(path: &Path, text: &str, cli: &Options) -> Result<BatchRequest, Vec<Issue>> {
    parse_with(path, text, cli, &super::any_cut_list)
}

/// [`parse`], reading only the cut lists `policy` allows.
pub fn parse_with(
    path: &Path,
    text: &str,
    cli: &Options,
    policy: super::CutListPolicy,
) -> Result<BatchRequest, Vec<Issue>> {
    let text = text.trim_start_matches('\u{feff}');
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut rdr = csv::ReaderBuilder::new()
        .comment(Some(b'#'))
        .trim(csv::Trim::All)
        .flexible(false)
        .from_reader(text.as_bytes());
    let mut issues = Vec::new();
    let headers: Vec<String> = match rdr.headers() {
        Ok(h) => h.iter().map(|s| s.to_ascii_lowercase()).collect(),
        Err(e) => return Err(vec![issue(path, 1, format!("cannot read the header row: {e}"))]),
    };
    let header_line = line_at(text, 0);
    for h in &headers {
        if !COLUMNS.contains(&h.as_str()) {
            issues.push(issue(
                path,
                header_line,
                format!("unknown column \"{h}\" (allowed: {})", COLUMNS.join(", ")),
            ));
        }
    }
    for (i, h) in headers.iter().enumerate() {
        if headers[..i].contains(h) {
            issues.push(issue(path, header_line, format!("column \"{h}\" appears more than once")));
        }
    }
    // `start` may be left out when the rows can be whole videos (upscaling, GIF export).
    let can_be_whole = cli.upscale.is_some()
        || cli.gif.is_some()
        || cli.fit.is_some()
        || headers.iter().any(|h| {
            h.starts_with("upscale_")
                || h.starts_with("gif_")
                || h.starts_with("fit")
                || h == "chapters"
                || h == "cut_list"
        });
    for required in ["input", "start"] {
        let optional = required == "start" && can_be_whole;
        if !optional && !headers.iter().any(|h| h == required) {
            issues.push(issue(path, header_line, format!("missing required column \"{required}\"")));
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let col = |name: &str| headers.iter().position(|h| h == name);
    let (c_input, c_start) = (col("input").expect("checked"), col("start"));
    let (c_end, c_dur, c_name, c_mode, c_out) =
        (col("end"), col("duration"), col("name"), col("mode"), col("output"));
    let c_up: Vec<Option<usize>> = COLUMNS[CLIP_COLUMNS..GIF_COLUMNS].iter().map(|c| col(c)).collect();
    let c_gif: Vec<Option<usize>> = COLUMNS[GIF_COLUMNS..GIF_END].iter().map(|c| col(c)).collect();
    let c_smart = col("smart_fallback");
    let c_fit: Vec<Option<usize>> = COLUMNS[FIT_COLUMNS..TC_COLUMN].iter().map(|c| col(c)).collect();
    let c_tc = col("start_timecode");
    let (c_ch, c_cl, c_kind, c_edl, c_from) =
        (col("chapters"), col("cut_list"), col("cut_list_kind"), col("edl_source"), col("from"));

    let mut sources: Vec<SourceRequest> = Vec::new();
    for record in rdr.records() {
        let record = match record {
            Ok(r) => r,
            Err(e) => {
                let line = e.position().map_or(0, |p| line_at(text, p.byte()));
                issues.push(issue(path, line, format!("malformed row: {e}")));
                continue;
            }
        };
        let line = record.position().map_or(0, |p| line_at(text, p.byte()));
        let get = |c: Option<usize>| c.and_then(|i| record.get(i)).map(unguard).filter(|v| !v.is_empty());
        let mut row_issues = Vec::new();
        let input = match get(Some(c_input)) {
            Some(i) => normalize(&resolve(&base, Path::new(i))),
            None => {
                row_issues.push("input is empty".to_owned());
                PathBuf::new()
            }
        };
        let upscale = upscale_cells(&c_up.iter().map(|&c| get(c)).collect::<Vec<_>>(), &mut row_issues);
        let gif = gif_cells(&c_gif.iter().map(|&c| get(c)).collect::<Vec<_>>(), &mut row_issues);
        let fit = fit_cells(&c_fit.iter().map(|&c| get(c)).collect::<Vec<_>>(), &mut row_issues);
        // A row with upscaling, GIF export or a fit on and no times is the whole video.
        let on = PartialOptions {
            upscale: upscale.clone(),
            gif: gif.clone(),
            fit: fit.clone(),
            ..PartialOptions::default()
        }
        .apply(cli);
        let upscaling = on.upscale.is_some() || on.gif.is_some() || on.fit.is_some();
        let no_times = get(c_start).is_none() && get(c_end).is_none() && get(c_dur).is_none();
        // A `chapters` or `cut_list` row stands for the video's clips (feature 006).
        let cuts = cut_cells(
            &base,
            [get(c_ch), get(c_cl), get(c_kind), get(c_edl)],
            policy,
            &mut row_issues,
            &mut issues,
        );
        let declarative = get(c_ch).is_some() || get(c_cl).is_some();
        if declarative && (!no_times || get(c_name).is_some()) {
            row_issues
                .push("a chapters or cut_list row must leave start, end, duration and name empty".into());
        }
        if declarative && get(c_from).is_some() {
            row_issues.push("from belongs on a clip row, not a chapters or cut_list row".into());
        }
        let from = match get(c_from).map(serde_json::from_str::<crate::request::ClipFrom>) {
            None => None,
            Some(Ok(f)) => Some(f),
            Some(Err(e)) => {
                row_issues.push(format!("from: {e}"));
                None
            }
        };
        let start = match get(c_start).map(TimeRef::parse) {
            Some(Ok(t)) => Some(t),
            Some(Err(e)) => {
                row_issues.push(format!("start: {e}"));
                None
            }
            None if declarative => Some(TimeRef::Clock(Ts::ZERO)),
            None if no_times && upscaling => Some(TimeRef::Clock(Ts::ZERO)),
            None => {
                row_issues.push("start is empty".into());
                None
            }
        };
        let end = match (get(c_end), get(c_dur)) {
            (Some(_), Some(_)) => {
                row_issues.push("give either end or duration, not both".into());
                None
            }
            (Some(e), None) => EndRef::parse(e).map_err(|e| row_issues.push(format!("end: {e}"))).ok(),
            (None, Some(d)) => TimeRef::parse(d.trim_start_matches('+'))
                .map(EndRef::Duration)
                .map_err(|e| row_issues.push(format!("duration: {e}")))
                .ok(),
            (None, None) => Some(EndRef::EndOfMedia),
        };
        let start_timecode = match get(c_tc).map(StartTimecode::parse) {
            None => None,
            Some(Ok(t)) => Some(t),
            Some(Err(e)) => {
                row_issues.push(format!("start_timecode: {e}"));
                None
            }
        };
        // A per-video setting: a blank cell takes the video's value from its other rows, and two
        // different values are an error (contracts/manifest.md).
        if let (Some(tc), Some(s)) = (&start_timecode, sources.iter().find(|s| s.path == input))
            && s.start_timecode.as_ref().is_some_and(|t| t != tc)
        {
            row_issues.push("start_timecode differs from an earlier row for this video".into());
        }
        let mode = match get(c_mode).map(str::to_ascii_lowercase).as_deref() {
            None => None,
            Some("fast") => Some(Mode::Fast),
            Some("accurate") => Some(Mode::Accurate),
            Some("smart") => Some(Mode::Smart),
            Some(other) => {
                row_issues.push(format!("mode must be fast, accurate or smart, not \"{other}\""));
                None
            }
        };
        let smart_fallback = match get(c_smart).map(str::to_ascii_lowercase).as_deref() {
            None => None,
            Some("true") => Some(true),
            Some("false") => Some(false),
            Some(other) => {
                row_issues.push(format!("smart_fallback must be true or false, not \"{other}\""));
                None
            }
        };
        // A video's rows give either clips, or one `chapters` or `cut_list` row.
        if let Some(s) = sources.iter().find(|s| s.path == input)
            && (declarative || !matches!(s.cuts, CutSource::Clips(_)))
        {
            row_issues.push(format!(
                "this video's rows give either clips, chapters or a cut list (see {})",
                s.origin
            ));
        }
        if !row_issues.is_empty() {
            issues.extend(row_issues.into_iter().map(|m| issue(path, line, m)));
            continue;
        }
        let overrides = PartialOptions {
            mode,
            smart_fallback,
            output_dir: get(c_out).map(|o| resolve(&base, Path::new(o))),
            upscale,
            gif,
            fit,
            ..PartialOptions::default()
        };
        if declarative {
            // Planned-out cut errors (inside the list) are already in `issues`.
            if let Some(cuts) = cuts {
                sources.push(SourceRequest {
                    path: input,
                    cuts,
                    start_timecode,
                    overrides,
                    origin: Origin::Line { file: path.to_path_buf(), line },
                });
            }
            continue;
        }
        let clip = ClipRequest {
            start: start.expect("checked"),
            end: end.expect("checked"),
            name: get(c_name).map(str::to_owned),
            overrides,
            origin: Origin::Line { file: path.to_path_buf(), line },
            from,
        };
        match sources.iter_mut().find(|s| s.path == input) {
            // Checked above: a video with clip rows has explicit clips.
            Some(s) => {
                if let CutSource::Clips(c) = &mut s.cuts {
                    c.push(clip);
                }
                if s.start_timecode.is_none() {
                    s.start_timecode = start_timecode;
                }
            }
            None => sources.push(SourceRequest {
                path: input,
                cuts: CutSource::Clips(vec![clip]),
                start_timecode,
                overrides: PartialOptions::default(),
                origin: Origin::Line { file: path.to_path_buf(), line },
            }),
        }
    }
    if issues.is_empty() && sources.is_empty() {
        issues.push(issue(path, 0, "the manifest contains no clips".into()));
    }
    if issues.is_empty() { Ok(BatchRequest { defaults: cli.clone(), sources }) } else { Err(issues) }
}

/// A row's `chapters`, `cut_list`, `cut_list_kind` and `edl_source` cells as the video's cuts:
/// `None` for a clip row or when a cell is wrong (`row_issues`); errors inside the list file go
/// to `issues` with the file's own lines.
fn cut_cells(
    base: &Path,
    [chapters, list, kind, edl_source]: [Option<&str>; 4],
    policy: super::CutListPolicy,
    row_issues: &mut Vec<String>,
    issues: &mut Vec<Issue>,
) -> Option<CutSource> {
    use crate::cutlist::{CutListKind, chapters::ChapterSelect};
    if list.is_none() {
        if kind.is_some() {
            row_issues.push("cut_list_kind needs a cut_list".into());
        }
        if edl_source.is_some() {
            row_issues.push("edl_source needs a cut_list".into());
        }
    }
    match (chapters, list) {
        (None, None) => None,
        (Some(_), Some(_)) => {
            row_issues.push("give only one of chapters or cut_list".into());
            None
        }
        (Some(c), None) if c.eq_ignore_ascii_case("all") => {
            Some(CutSource::Chapters { select: ChapterSelect::all() })
        }
        // Titles: the JSON manifest's object, `{"numbers": "2", "titles": ["Q&A"]}`.
        (Some(c), None) if c.trim_start().starts_with('{') => {
            match serde_json::from_str(c)
                .map_err(|e| e.to_string())
                .and_then(|v| super::manifest_json::chapter_select(&v, "").map_err(|(_, m)| m))
            {
                Ok(select) => Some(CutSource::Chapters { select }),
                Err(e) => {
                    row_issues.push(format!("chapters: {e}"));
                    None
                }
            }
        }
        (Some(c), None) => match ChapterSelect::parse_numbers(c) {
            Ok(numbers) => {
                Some(CutSource::Chapters { select: ChapterSelect { numbers, titles: Vec::new() } })
            }
            Err(e) => {
                row_issues.push(format!("chapters: {e} (or all)"));
                None
            }
        },
        (None, Some(l)) => {
            let kind = match kind {
                None => None,
                Some(k) if k.eq_ignore_ascii_case("auto") => None,
                Some(k) => match serde_json::from_value::<CutListKind>(k.to_ascii_lowercase().into()) {
                    Ok(k) => Some(k),
                    Err(_) => {
                        row_issues.push(format!(
                            "unknown cut-list kind \"{k}\" (expected auto, clips, youtube, edl, losslesscut or losslesscut-frames)"
                        ));
                        return None;
                    }
                },
            };
            let not_edl = "edl_source applies only to an EDL";
            if edl_source.is_some() && kind.is_some_and(|k| k != CutListKind::Edl) {
                row_issues.push(not_edl.into());
                return None;
            }
            let list = match policy(&resolve(base, Path::new(l))) {
                Ok(list) => list,
                Err(m) => {
                    row_issues.push(format!("cut_list: {m}"));
                    return None;
                }
            };
            match crate::cutlist::load(&list, kind, edl_source) {
                Ok(cuts) => {
                    if edl_source.is_some()
                        && !matches!(&cuts, CutSource::List(c) if c.kind == CutListKind::Edl)
                    {
                        row_issues.push(format!("{not_edl}; {} isn't one", list.display()));
                        return None;
                    }
                    Some(cuts)
                }
                Err(mut e) => {
                    issues.append(&mut e);
                    None
                }
            }
        }
    }
}

/// The lowercase word an option enum serializes to (`blur`, `cpu`, …).
fn word<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// The row's `upscale_*` cells (in `COLUMNS` order) as one layer: any non-empty cell turns
/// upscaling on, `upscale_preset=off` turns it off. `None` = all empty (inherited).
fn upscale_cells(cells: &[Option<&str>], issues: &mut Vec<String>) -> Option<PartialUpscale> {
    if cells.iter().all(Option::is_none) {
        return None;
    }
    fn choice<T: serde::de::DeserializeOwned>(
        col: &str,
        v: Option<&str>,
        allowed: &str,
        issues: &mut Vec<String>,
    ) -> Option<T> {
        let v = v?;
        serde_json::from_value(serde_json::Value::String(v.to_ascii_lowercase()))
            .map_err(|_| issues.push(format!("{col} must be one of {allowed}, not {v:?}")))
            .ok()
    }
    let [preset, reframe, tier, hdr, motion, crf] = cells else { unreachable!("six upscale columns") };
    if preset.is_some_and(|p| p.eq_ignore_ascii_case("off")) {
        if cells[1..].iter().any(Option::is_some) {
            issues.push("upscale_preset=off cannot be combined with other upscale_* values".into());
        }
        return Some(PartialUpscale { enabled: Some(false), ..PartialUpscale::default() });
    }
    let crf = crf.map(|c| match c.parse::<u8>() {
        Ok(n) if n <= MAX_CRF => Some(n),
        _ => {
            issues.push(format!("upscale_crf must be a whole number from 0 to {MAX_CRF}, not {c:?}"));
            None
        }
    });
    Some(PartialUpscale {
        enabled: None,
        preset: preset.map(str::to_owned),
        reframe: choice("upscale_reframe", *reframe, "smart, center, blur", issues),
        tier: choice("upscale_tier", *tier, "auto, cpu, gpu, ai", issues),
        hdr: choice("upscale_hdr", *hdr, "sdr, keep", issues),
        motion: choice("upscale_motion", *motion, "calm, normal, fast", issues),
        crf,
    })
}

/// The row's `gif_*` cells (in `COLUMNS` order) as one layer: any non-empty cell turns GIF export
/// on, `gif_target=off` turns it off (contracts/manifest-gif.md). `None` = all empty.
fn gif_cells(cells: &[Option<&str>], issues: &mut Vec<String>) -> Option<crate::gif::PartialGif> {
    use crate::gif::{BudgetSpec, PartialGif};
    if cells.iter().all(Option::is_none) {
        return None;
    }
    let [
        target,
        format,
        shape,
        framing,
        width,
        fps,
        colours,
        dither,
        lossy,
        lp,
        budget,
        hard,
        trim,
        engine,
        optimise,
        strict,
    ] = cells
    else {
        unreachable!("sixteen gif columns")
    };
    if target.is_some_and(|t| t.eq_ignore_ascii_case("off")) {
        if cells[1..].iter().any(Option::is_some) {
            issues.push("gif_target=off cannot be combined with other gif_* values".into());
        }
        return Some(PartialGif { enabled: Some(false), ..PartialGif::default() });
    }
    fn choice<T: serde::de::DeserializeOwned>(
        col: &str,
        v: Option<&str>,
        allowed: &str,
        issues: &mut Vec<String>,
    ) -> Option<T> {
        let v = v?;
        serde_json::from_value(serde_json::Value::String(v.to_ascii_lowercase()))
            .map_err(|_| issues.push(format!("{col} must be one of {allowed}, not {v:?}")))
            .ok()
    }
    fn number<T: std::str::FromStr + PartialOrd + std::fmt::Display>(
        col: &str,
        v: Option<&str>,
        (lo, hi): (T, T),
        issues: &mut Vec<String>,
    ) -> Option<Option<T>> {
        let v = v?;
        match v.parse::<T>() {
            Ok(n) if n >= lo && n <= hi => Some(Some(n)),
            _ => {
                issues.push(format!("{col} must be a whole number from {lo} to {hi}, not {v:?}"));
                None
            }
        }
    }
    fn flag(col: &str, v: Option<&str>, issues: &mut Vec<String>) -> Option<bool> {
        match v?.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            other => {
                issues.push(format!("{col} must be true or false (yes/no, 1/0), not {other:?}"));
                None
            }
        }
    }
    let size = |col: &str, v: &str, issues: &mut Vec<String>| {
        crate::gif::parse_size(v).map_err(|e| issues.push(format!("{col}: {e}"))).ok()
    };
    let hard = hard.and_then(|h| size("gif_hard_limit", h, issues));
    let budget = match budget {
        Some(b) if b.eq_ignore_ascii_case("none") && hard.is_some() => {
            issues.push("gif_hard_limit cannot be combined with gif_budget=none".into());
            None
        }
        Some(b) if b.eq_ignore_ascii_case("none") => Some(None),
        Some(b) => size("gif_budget", b, issues).map(|soft| Some(BudgetSpec { soft: Some(soft), hard })),
        None => hard.map(|h| Some(BudgetSpec { soft: None, hard: Some(h) })),
    };
    let loop_count = lp.and_then(|v| {
        if v.eq_ignore_ascii_case("forever") {
            return Some(crate::gif::LoopCount::Forever);
        }
        match v.parse::<u16>() {
            Ok(n @ 1..) => Some(crate::gif::LoopCount::Plays(n)),
            _ => {
                issues.push(format!(
                    "gif_loop must be forever or a number of plays from 1 to 65535, not {v:?}"
                ));
                None
            }
        }
    });
    let dither = dither.and_then(|d| {
        crate::gif::target::Dither::parse(d)
            .map(Some)
            .map_err(|_| {
                issues.push(format!(
                    "gif_dither must be one of none, bayer, bayer:S, floyd-steinberg, sierra, not {d:?}"
                ))
            })
            .ok()
    });
    let format: Option<crate::gif::Format> = choice("gif_format", *format, "gif, mp4", issues);
    // Out-of-range numbers are reported by `number` below; this adds the GIF-only limit.
    if let Some(f) = fps.and_then(|f| f.parse::<u32>().ok()).filter(|f| (1..=timing::MP4_MAX_FPS).contains(f))
        && let Err(e) = timing::validate_for(f, format == Some(crate::gif::Format::Mp4))
    {
        issues.push(format!("gif_fps: {e}"));
    }
    Some(PartialGif {
        enabled: None,
        target: target.map(str::to_owned),
        format,
        shape: choice("gif_shape", *shape, "source, 9:16, 4:5, 1:1", issues),
        framing: choice("gif_framing", *framing, "smart, center, blur", issues),
        width: number("gif_width", *width, (64u32, 1920), issues),
        fps: number("gif_fps", *fps, (1u32, timing::MP4_MAX_FPS), issues),
        colours: number("gif_colours", *colours, (2u16, 256), issues),
        dither,
        lossy: number("gif_lossy", *lossy, (0u16, 200), issues),
        loop_count,
        budget,
        allow_trim: flag("gif_allow_trim", *trim, issues),
        engine: choice("gif_engine", *engine, "auto, builtin, gifski", issues),
        optimise: flag("gif_optimise", *optimise, issues),
        strict_engine: flag("gif_strict_engine", *strict, issues),
    })
}

/// The row's `fit*` cells (feature 005, contracts/manifest-fit.md): `fit` is a target id or
/// `none` (turns an inherited fit off); any non-empty cell turns a fit on. `None` = all empty.
fn fit_cells(cells: &[Option<&str>], issues: &mut Vec<String>) -> Option<crate::fit::PartialFit> {
    use crate::fit::PartialFit;
    if cells.iter().all(Option::is_none) {
        return None;
    }
    let [target, max_size, max_length, trim] = cells else { unreachable!("four fit columns") };
    if target.is_some_and(|t| t.eq_ignore_ascii_case("none")) {
        if cells[1..].iter().any(Option::is_some) {
            issues.push("fit=none cannot be combined with other fit_* values".into());
        }
        return Some(PartialFit { enabled: Some(false), ..PartialFit::default() });
    }
    let max_size = max_size.and_then(|v| {
        crate::fit::parse_size(v).map(|b| Some(Some(b))).unwrap_or_else(|e| {
            issues.push(format!("fit_max_size: {e}"));
            None
        })
    });
    let max_length = max_length.and_then(|v| match Ts::parse(v) {
        Ok(t) if t > Ts::ZERO => Some(Some(t)),
        _ => {
            issues.push(format!("fit_max_length must be a duration such as 5:00 or 300, not {v:?}"));
            None
        }
    });
    let allow_trim = trim.and_then(|v| match v.to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        other => {
            issues.push(format!("fit_allow_trim must be true or false (yes/no, 1/0), not {other:?}"));
            None
        }
    });
    Some(PartialFit { enabled: None, target: target.map(str::to_owned), max_size, max_length, allow_trim })
}

/// The `fit*` cells of a row resolved to `f` (written in full; `none` when off).
fn fit_row(f: Option<&crate::fit::FitOptions>) -> [String; 4] {
    match f {
        None => ["none".into(), String::new(), String::new(), String::new()],
        Some(f) => [
            f.target.clone(),
            f.max_size.map(|b| b.to_string()).unwrap_or_default(),
            f.max_length
                .map(|t| match time_value(t) {
                    serde_json::Value::String(s) => s,
                    v => v.to_string(),
                })
                .unwrap_or_default(),
            f.allow_trim.to_string(),
        ],
    }
}

/// The `gif_*` cells of a row with GIF export resolved to `g` (written in full, as for upscale).
fn gif_row(g: Option<&crate::gif::GifOptions>) -> Vec<String> {
    let Some(g) = g else {
        let mut off = vec!["off".to_owned()];
        off.resize(GIF_END - GIF_COLUMNS, String::new());
        return off;
    };
    let opt = |v: Option<String>| v.unwrap_or_default();
    let (budget, hard) = match g.budget {
        None => ("none".to_owned(), String::new()),
        Some(b) => (opt(b.soft.map(|v| v.to_string())), opt(b.hard.map(|v| v.to_string()))),
    };
    let lp = match g.loop_count {
        crate::gif::LoopCount::Forever => "forever".to_owned(),
        crate::gif::LoopCount::Plays(n) => n.to_string(),
    };
    vec![
        g.target.clone(),
        word(&g.format),
        word(&g.shape),
        word(&g.framing),
        opt(g.width.map(|v| v.to_string())),
        opt(g.fps.map(|v| v.to_string())),
        opt(g.colours.map(|v| v.to_string())),
        opt(g.dither.map(|d| d.label())),
        opt(g.lossy.map(|v| v.to_string())),
        lp,
        budget,
        hard,
        g.allow_trim.to_string(),
        word(&g.engine),
        g.optimise.to_string(),
        g.strict_engine.to_string(),
    ]
}

/// 1-based line of the record starting at `byte`. The csv crate reports a record that follows a
/// comment at the comment's position (and its own line counter skips comments), so skip forward
/// over comment and blank lines.
fn line_at(text: &str, byte: u64) -> usize {
    let mut pos = (byte as usize).min(text.len());
    let mut line = text.as_bytes()[..pos].iter().filter(|&&b| b == b'\n').count() + 1;
    loop {
        let rest = &text[pos..];
        let this = rest.split('\n').next().unwrap_or("");
        let skippable = this.trim_start().starts_with('#') || this.trim().is_empty();
        if !skippable || this.len() == rest.len() {
            return line;
        }
        pos += this.len() + 1;
        line += 1;
    }
}

fn issue(file: &Path, line: usize, message: String) -> Issue {
    Issue {
        severity: Severity::Error,
        code: crate::error::IssueCode::InvalidInput,
        origin: Origin::Line { file: file.to_path_buf(), line },
        message,
        detail: None,
    }
}

/// The characters that make a spreadsheet run a cell as a formula (CSV injection); a leading tab
/// or carriage return is skipped by some spreadsheets before `=` (security review 006 T064 L3).
const FORMULA: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Whether `s` starts with a `'` that [`guard`] added: one followed by a formula character or
/// another `'`.
fn guarded(s: &str) -> bool {
    s.strip_prefix('\'').is_some_and(|r| r.starts_with(FORMULA) || r.starts_with('\''))
}

/// A cell for export: one a spreadsheet would run as a formula gets a leading `'`, the usual
/// guard; so does one that already reads as guarded, so [`unguard`] restores every value.
fn guard(s: &str) -> std::borrow::Cow<'_, str> {
    if s.starts_with(FORMULA) || guarded(s) { format!("'{s}").into() } else { s.into() }
}

/// A cell as read: [`guard`]'s `'` dropped.
fn unguard(s: &str) -> &str {
    if guarded(s) { &s[1..] } else { s }
}

/// Drops `.` components so `a.mp4` and `./a.mp4` group as the same source.
fn normalize(p: &Path) -> PathBuf {
    p.components().filter(|c| !matches!(c, std::path::Component::CurDir)).collect()
}

fn resolve(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { base.join(p) }
}

/// A video's CSV rows: one per clip; a video cut by chapters or a cut list is one row without
/// times.
fn rows(s: &SourceRequest) -> Vec<Option<&ClipRequest>> {
    match &s.cuts {
        CutSource::Clips(c) => c.iter().map(Some).collect(),
        CutSource::Chapters { .. } | CutSource::List(_) => vec![None],
    }
}

/// Writes a CSV manifest. Per-source options are folded into each row; options CSV cannot express
/// (container, name template, streams…) are not written — use JSON to keep them.
pub fn write(req: &BatchRequest) -> String {
    let resolved = |s: &SourceRequest, c: Option<&ClipRequest>| {
        let o = s.overrides.apply(&req.defaults);
        c.map_or_else(|| o.clone(), |c| c.overrides.apply(&o))
    };
    let any = |f: &dyn Fn(&Options) -> bool| {
        req.sources.iter().any(|s| rows(s).into_iter().any(|c| f(&resolved(s, c))))
    };
    let upscaled = any(&|o| o.upscale.is_some());
    let gifs = any(&|o| o.gif.is_some());
    let fits = any(&|o| o.fit.is_some());
    // Feature 004: only when some row is strict, right after `mode` (plain exports unchanged).
    let strict = any(&|o| !o.smart_fallback);
    let mut columns: Vec<&str> = COLUMNS[..CLIP_COLUMNS].to_vec();
    if strict {
        columns.insert(MODE_COLUMN + 1, COLUMNS[GIF_END]);
    }
    if upscaled {
        columns.extend(&COLUMNS[CLIP_COLUMNS..GIF_COLUMNS]);
    }
    if gifs {
        columns.extend(&COLUMNS[GIF_COLUMNS..GIF_END]);
    }
    if fits {
        columns.extend(&COLUMNS[FIT_COLUMNS..TC_COLUMN]);
    }
    let timecodes = req.sources.iter().any(|s| s.start_timecode.is_some());
    if timecodes {
        columns.push(COLUMNS[TC_COLUMN]);
    }
    let cut_sources = req.sources.iter().any(|s| !matches!(s.cuts, CutSource::Clips(_)));
    if cut_sources {
        columns.extend(&COLUMNS[CUT_COLUMNS..FROM_COLUMN]);
    }
    let froms = req.sources.iter().any(|s| s.clips().iter().any(|c| c.from.is_some()));
    if froms {
        columns.push(COLUMNS[FROM_COLUMN]);
    }
    let mut w = csv::Writer::from_writer(Vec::new());
    let _ = w.write_record(&columns);
    let text = |t: &TimeRef| match time_ref_value(t) {
        serde_json::Value::String(s) => s,
        v => v.to_string(),
    };
    for s in &req.sources {
        for c in rows(s) {
            let o = resolved(s, c);
            let (start, end, dur) = match c.map(|c| &c.end) {
                None => (String::new(), String::new(), String::new()),
                Some(EndRef::At(t)) => (text(&c.expect("a clip").start), text(t), String::new()),
                Some(EndRef::Duration(d)) => (text(&c.expect("a clip").start), String::new(), text(d)),
                Some(EndRef::EndOfMedia) => (text(&c.expect("a clip").start), "end".into(), String::new()),
            };
            let mode = match o.mode {
                Mode::Fast => "fast",
                Mode::Accurate => "accurate",
                Mode::Smart => "smart",
            };
            let mut row = vec![
                s.path.to_string_lossy().into_owned(),
                start,
                end,
                dur,
                c.and_then(|c| c.name.clone()).unwrap_or_default(),
                mode.to_owned(),
            ];
            if strict {
                row.push(o.smart_fallback.to_string());
            }
            row.push(o.output_dir.as_deref().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default());
            if upscaled {
                match &o.upscale {
                    // Written in full so the row does not depend on the defaults it is read with
                    // (except an unset crf: CSV cannot say "the preset's", so it is inherited).
                    Some(u) => row.extend([
                        u.preset.clone(),
                        word(&u.reframe),
                        word(&u.tier),
                        word(&u.hdr),
                        word(&u.motion),
                        u.crf.map(|c| c.to_string()).unwrap_or_default(),
                    ]),
                    None => {
                        row.extend(["off".to_owned(), "".into(), "".into(), "".into(), "".into(), "".into()])
                    }
                }
            }
            if gifs {
                row.extend(gif_row(o.gif.as_ref()));
            }
            if fits {
                row.extend(fit_row(o.fit.as_ref()));
            }
            if timecodes {
                row.push(s.start_timecode.as_ref().map(StartTimecode::written).unwrap_or_default());
            }
            if cut_sources {
                let (mut ch, mut list, mut kind, mut edl) =
                    (String::new(), String::new(), String::new(), String::new());
                match &s.cuts {
                    CutSource::Chapters { select } if select.is_all() => ch = "all".into(),
                    CutSource::Chapters { select } if select.titles.is_empty() => ch = select.numbers_text(),
                    // With titles, the JSON manifest's object (read back the same way).
                    CutSource::Chapters { select } => {
                        ch = super::manifest_json::chapters_value(select).to_string()
                    }
                    CutSource::List(l) => {
                        list = l.file.to_string_lossy().into_owned();
                        kind = l.kind.as_str().into();
                        edl = l.edl_source.clone().unwrap_or_default();
                    }
                    CutSource::Clips(_) => {}
                }
                row.extend([ch, list, kind, edl]);
            }
            if froms {
                let f = c.and_then(|c| c.from.as_ref());
                row.push(f.map(|f| serde_json::to_string(f).unwrap_or_default()).unwrap_or_default());
            }
            let _ = w.write_record(row.iter().map(|c| guard(c).into_owned()));
        }
    }
    String::from_utf8(w.into_inner().unwrap_or_default()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::EndSpec;

    fn s(x: f64) -> Ts {
        Ts::from_secs_f64(x)
    }

    #[test]
    fn parses_groups_and_resolves() {
        let text = "\u{feff}input,start,end,duration,name,mode,output\n\
                    # comment\n\
                    match12.mkv,0:45,1:10,,opening goal,,\n\
                    /abs/match13.mp4,30,,12.5,,accurate,\n\
                    match12.mkv, 2:00 ,end,,\"a, b\",FAST,out\n";
        let req = parse(Path::new("/m/jobs.csv"), text, &Options::default()).unwrap();
        assert_eq!(req.sources.len(), 2);
        assert_eq!(req.sources[0].path, PathBuf::from("/m/match12.mkv"));
        let c = &req.sources[0].clips();
        assert_eq!(c.len(), 2);
        assert_eq!((&c[0].start, &c[0].end), (&s(45.0).into(), &EndSpec::At(s(70.0)).into()));
        assert_eq!(
            (&c[1].start, &c[1].end, c[1].name.as_deref()),
            (&s(120.0).into(), &EndRef::EndOfMedia, Some("a, b"))
        );
        assert_eq!(c[1].overrides.output_dir.as_deref(), Some(Path::new("/m/out")));
        assert_eq!(c[1].overrides.mode, Some(Mode::Fast));
        assert_eq!(req.sources[1].clips()[0].end, EndSpec::Duration(s(12.5)));
        assert!(matches!(c[0].origin, Origin::Line { line: 3, .. }));
    }

    #[test]
    fn column_order_is_free_and_optional_columns_may_be_missing() {
        let req = parse(Path::new("j.csv"), "start,input\n5,a.mp4\n", &Options::default()).unwrap();
        assert_eq!(req.sources[0].clips()[0].end, EndSpec::EndOfMedia);
    }

    #[test]
    fn reports_errors_by_line() {
        let err =
            parse(Path::new("j.csv"), "input,start,bogus\na.mp4,1,x\n", &Options::default()).unwrap_err();
        assert!(err[0].message.contains("unknown column \"bogus\""));
        let err = parse(Path::new("j.csv"), "end,name\n1,x\n", &Options::default()).unwrap_err();
        assert_eq!(err.len(), 2, "both required columns reported");
        let text = "input,start,end,duration,mode\na.mp4,1,2,,\na.mp4,1:7x,2,,\n,1,2,,\na.mp4,1,2,3,\na.mp4,1,2,,slow\na.mp4,1,2\n";
        let err = parse(Path::new("j.csv"), text, &Options::default()).unwrap_err();
        let lines: Vec<usize> = err
            .iter()
            .map(|i| match i.origin {
                Origin::Line { line, .. } => line,
                _ => 0,
            })
            .collect();
        assert_eq!(lines, [3, 4, 5, 6, 7]);
    }

    #[test]
    fn comments_above_header_quoting_and_duplicates() {
        let text = "# jobs\n\n# more\ninput,start,end,name\n# c\na.mp4,1,2,\"a, \"\"quoted\"\"\nname\"\nb.mp4,1:7x,2,\n";
        let err = parse(Path::new("j.csv"), text, &Options::default()).unwrap_err();
        assert_eq!(err.len(), 1);
        assert!(matches!(err[0].origin, Origin::Line { line: 8, .. }), "{:?}", err[0]);
        let ok = parse(Path::new("j.csv"), &text.replace("1:7x", "3"), &Options::default()).unwrap();
        assert_eq!(ok.sources[0].clips()[0].name.as_deref(), Some("a, \"quoted\"\nname"));
        assert!(matches!(ok.sources[0].clips()[0].origin, Origin::Line { line: 6, .. }));
        let err =
            parse(Path::new("j.csv"), "# x\ninput,start,input\na,1,b\n", &Options::default()).unwrap_err();
        assert!(err[0].message.contains("more than once"));
        assert!(matches!(err[0].origin, Origin::Line { line: 2, .. }), "{:?}", err[0]);
    }

    #[test]
    fn invalid_utf8_is_an_error_with_a_line() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("j.csv");
        std::fs::write(&p, b"input,start\na.mp4,1\nb\xff.mp4,2\n").unwrap();
        let err = load(&p, &Options::default()).unwrap_err();
        assert!(err[0].message.contains("UTF-8") && matches!(err[0].origin, Origin::Line { line: 3, .. }));
    }

    fn up(req: &BatchRequest, v: usize, c: usize) -> Option<crate::upscale::UpscaleOptions> {
        let src = &req.sources[v];
        src.clips()[c].overrides.apply(&src.overrides.apply(&req.defaults)).upscale
    }

    /// `upscale_*` columns, `off`, whole-video rows (T075).
    #[test]
    fn upscale_columns() {
        use crate::upscale::{Reframe, TierChoice};
        let text = "input,start,end,upscale_preset,upscale_reframe,upscale_tier,upscale_crf\n\
                    low.mp4,,,phone-fill,,,\n\
                    land.mp4,1,5,reddit-916,BLUR,cpu,20\n\
                    land.mp4,6,8,,,,\n\
                    slides.mp4,,,,center,,\n";
        let req = parse(Path::new("/m/j.csv"), text, &Options::default()).unwrap();
        let low = &req.sources[0].clips()[0];
        assert_eq!((&low.start, &low.end), (&Ts::ZERO.into(), &EndRef::EndOfMedia), "whole video");
        assert_eq!(up(&req, 0, 0).unwrap().preset, "phone-fill");
        let land = up(&req, 1, 0).unwrap();
        assert_eq!(
            (land.preset.as_str(), land.reframe, land.tier, land.crf),
            ("reddit-916", Reframe::Blur, TierChoice::Cpu, Some(20))
        );
        assert_eq!(up(&req, 1, 1), None, "a row without upscale cells is a plain clip");
        assert_eq!(up(&req, 2, 0).unwrap().reframe, Reframe::Center);
        // Turned on from the command line, `off` turns a row back to a plain clip.
        let cli = Options { upscale: Some(crate::upscale::UpscaleOptions::default()), ..Options::default() };
        let req =
            parse(Path::new("j.csv"), "input,start,end,upscale_preset\na.mp4,1,2,off\nb.mp4,,,\n", &cli)
                .unwrap();
        assert_eq!(up(&req, 0, 0), None);
        assert_eq!(up(&req, 1, 0).unwrap().preset, "phone-fill");
        // `start` may be left out entirely when rows can be whole videos.
        let req =
            parse(Path::new("j.csv"), "input,upscale_preset\na.mp4,duo\n", &Options::default()).unwrap();
        assert_eq!(req.sources[0].clips()[0].end, EndSpec::EndOfMedia);
    }

    #[test]
    fn upscale_cell_errors_are_reported_by_line() {
        let text = "input,start,end,upscale_preset,upscale_reframe,upscale_tier,upscale_hdr,upscale_motion,upscale_crf\n\
                    a.mp4,1,2,,wide,,,,\n\
                    a.mp4,1,2,,,quantum,,,\n\
                    a.mp4,1,2,,,,dolby,,\n\
                    a.mp4,1,2,,,,,warp,\n\
                    a.mp4,1,2,,,,,,52\n\
                    a.mp4,1,2,off,blur,,,,\n\
                    a.mp4,,,,,,,,\n\
                    a.mp4,,5,duo,,,,,\n";
        let err = parse(Path::new("j.csv"), text, &Options::default()).unwrap_err();
        let at: Vec<(usize, &str)> = err
            .iter()
            .map(|i| match i.origin {
                Origin::Line { line, .. } => (line, i.message.as_str()),
                _ => (0, ""),
            })
            .collect();
        let lines: Vec<usize> = at.iter().map(|a| a.0).collect();
        assert_eq!(lines, [2, 3, 4, 5, 6, 7, 8, 9], "{at:?}");
        assert!(at[0].1.contains("upscale_reframe must be one of smart, center, blur"), "{}", at[0].1);
        assert!(at[4].1.contains("0 to 51"), "{}", at[4].1);
        assert!(at[6].1.contains("start is empty"), "a plain row still needs a start: {}", at[6].1);
        assert!(
            at[7].1.contains("start is empty"),
            "an end without a start is not a whole video: {}",
            at[7].1
        );
        // Unknown columns are still rejected, and `start` is required without upscale columns.
        assert!(
            parse(Path::new("j.csv"), "input,start,upscale_scale\na,1,2\n", &Options::default()).is_err()
        );
        assert!(parse(Path::new("j.csv"), "input\na.mp4\n", &Options::default()).is_err());
    }

    #[test]
    fn upscale_rows_round_trip() {
        let text = "input,start,end,upscale_preset,upscale_tier,upscale_crf\n/v/a.mp4,,,duo,cpu,18\n/v/b.mp4,1,2,,,\n";
        let req = parse(Path::new("/m/j.csv"), text, &Options::default()).unwrap();
        let written = write(&req);
        assert!(
            written.starts_with("input,start,end,duration,name,mode,output,upscale_preset,"),
            "{written}"
        );
        let again = parse(Path::new("/m/j.csv"), &written, &Options::default()).unwrap();
        assert_eq!((up(&again, 0, 0), up(&again, 1, 0)), (up(&req, 0, 0), up(&req, 1, 0)));
        for (a, b) in req.sources.iter().zip(&again.sources) {
            assert_eq!((&a.clips()[0].start, &a.clips()[0].end), (&b.clips()[0].start, &b.clips()[0].end));
        }
        // Even when read with upscaling on from the command line.
        let cli = Options { upscale: Some(crate::upscale::UpscaleOptions::default()), ..Options::default() };
        assert_eq!(up(&parse(Path::new("/m/j.csv"), &written, &cli).unwrap(), 1, 0), None);
        // A plain manifest keeps the 001 columns.
        let plain = parse(Path::new("/m/j.csv"), "input,start\n/v/a.mp4,1\n", &Options::default()).unwrap();
        assert!(write(&plain).starts_with("input,start,end,duration,name,mode,output\n"));
    }

    fn gif_of(req: &BatchRequest, v: usize, c: usize) -> Option<crate::gif::GifOptions> {
        let src = &req.sources[v];
        src.clips()[c].overrides.apply(&src.overrides.apply(&req.defaults)).gif
    }

    /// T060: each `gif_*` column, `off`, sizes and booleans, optional `start`, errors by row.
    #[test]
    fn gif_columns() {
        use crate::gif::{Format, LoopCount, Shape};
        let text = "input,start,end,gif_target,gif_format,gif_shape,gif_framing,gif_width,gif_fps,gif_colours,gif_dither,gif_lossy,gif_loop,gif_budget,gif_hard_limit,gif_allow_trim,gif_engine,gif_optimise,gif_strict_engine\n\
                    a.mp4,1,3,reddit-comment,mp4,4:5,blur,480,20,128,bayer:5,60,3,2MB,4MB,yes,builtin,no,1\n\
                    a.mp4,5,6,off,,,,,,,,,,,,,,,\n\
                    b.mp4,,,,,,,,,,,,,none,,,,,\n";
        let req = parse(Path::new("/m/j.csv"), text, &Options::default()).unwrap();
        let g = gif_of(&req, 0, 0).unwrap();
        assert_eq!((g.target.as_str(), g.format, g.shape), ("reddit-comment", Format::Mp4, Shape::Feed));
        assert_eq!((g.width, g.fps, g.colours, g.lossy), (Some(480), Some(20), Some(128), Some(60)));
        assert_eq!(g.loop_count, LoopCount::Plays(3));
        let b = g.budget.unwrap();
        assert_eq!((b.soft, b.hard), (Some(2_000_000), Some(4_000_000)));
        assert_eq!((g.allow_trim, g.optimise, g.strict_engine), (true, false, true));
        assert_eq!(gif_of(&req, 0, 1), None, "gif_target=off");
        let whole = gif_of(&req, 1, 0).unwrap();
        assert_eq!(
            (whole.budget, &req.sources[1].clips()[0].start),
            (None, &Ts::ZERO.into()),
            "none, and no start: whole video"
        );

        let bad = "input,start,end,gif_target,gif_dither,gif_loop,gif_allow_trim,gif_width\n\
                   a.mp4,1,2,off,none,,,\n\
                   a.mp4,1,2,,dots,0,maybe,4000\n";
        let err = parse(Path::new("j.csv"), bad, &Options::default()).unwrap_err();
        let at: Vec<(usize, String)> = err
            .iter()
            .map(|i| match &i.origin {
                Origin::Line { line, .. } => (*line, i.message.clone()),
                _ => (0, i.message.clone()),
            })
            .collect();
        assert!(at.iter().any(|(l, m)| *l == 2 && m.contains("gif_target=off cannot be combined")), "{at:?}");
        assert!(
            at.iter().any(|(l, m)| *l == 3
                && m.starts_with("gif_dither must be one of none, bayer, bayer:S, floyd-steinberg, sierra")),
            "{at:?}"
        );
        assert!(at.iter().any(|(l, m)| *l == 3 && m.starts_with("gif_loop must be")), "{at:?}");
        assert!(
            at.iter().any(|(l, m)| *l == 3 && m.starts_with("gif_allow_trim must be true or false")),
            "{at:?}"
        );
        assert!(
            at.iter()
                .any(|(l, m)| *l == 3 && m.starts_with("gif_width must be a whole number from 64 to 1920")),
            "{at:?}"
        );
    }

    /// The core frame-rate rule: a GIF stops at 50 fps, a Reddit MP4 at 60; one message per row.
    #[test]
    fn gif_fps_follows_the_format() {
        let ok = "input,start,end,gif_format,gif_fps\na.mp4,1,2,mp4,60\n";
        assert_eq!(
            gif_of(&parse(Path::new("j.csv"), ok, &Options::default()).unwrap(), 0, 0).unwrap().fps,
            Some(60)
        );
        let bad = "input,start,end,gif_format,gif_fps\na.mp4,1,2,,51\na.mp4,1,2,mp4,61\n";
        let err = parse(Path::new("j.csv"), bad, &Options::default()).unwrap_err();
        let msgs: Vec<&str> = err.iter().map(|i| i.message.as_str()).collect();
        assert_eq!(msgs.len(), 2, "{msgs:?}");
        assert!(msgs[0].contains("50 fps or less"), "{msgs:?}");
        assert!(msgs[1].starts_with("gif_fps must be a whole number from 1 to 60"), "{msgs:?}");
    }

    #[test]
    fn gif_rows_round_trip_and_plain_manifests_stay_plain() {
        let text = "input,start,end,gif_target,gif_dither,gif_budget\n/v/a.mp4,1,2,reddit-comment,floyd-steinberg,3MB\n/v/b.mp4,1,2,off,,\n";
        let req = parse(Path::new("/m/j.csv"), text, &Options::default()).unwrap();
        let written = write(&req);
        assert!(written.lines().next().unwrap().ends_with(",gif_optimise,gif_strict_engine"), "{written}");
        let again = parse(Path::new("/m/j.csv"), &written, &Options::default()).unwrap();
        assert_eq!(gif_of(&again, 0, 0), gif_of(&req, 0, 0));
        assert_eq!(gif_of(&again, 1, 0), None);
        let plain =
            parse(Path::new("/m/j.csv"), "input,start,end\n/v/a.mp4,1,2\n", &Options::default()).unwrap();
        assert!(!write(&plain).contains("gif_"), "the writer emits gif_* only when needed");
    }

    #[test]
    fn write_then_parse_round_trips() {
        let text = "input,start,end,duration,name,mode,output\n/v/a.mp4,00:00:01.500,,2,x,accurate,/o\n/v/b.mp4,1.234567,end,,,fast,\n";
        let req = parse(Path::new("/m/j.csv"), text, &Options::default()).unwrap();
        let again = parse(Path::new("/m/j.csv"), &write(&req), &Options::default()).unwrap();
        for (a, b) in req.sources.iter().zip(&again.sources) {
            assert_eq!(a.path, b.path);
            for (x, y) in a.clips().iter().zip(b.clips()) {
                assert_eq!((&x.start, &x.end, &x.name), (&y.start, &y.end, &y.name));
                assert_eq!(x.overrides.output_dir, y.overrides.output_dir);
            }
        }
    }

    /// Cells a spreadsheet would run as a formula (`=`, `+`, `-`, `@`) are written with a
    /// leading `'`, which the reader drops again: every value round-trips, and a hand-written
    /// cell that starts with `'` and something else is read as it is.
    #[test]
    fn formula_cells_are_guarded_and_round_trip() {
        let names = ["=HYPERLINK(\"x\")", "+1", "-take", "@sum", "'=x", "''", "'plain", "'", "a=b"];
        let mut text = "input,start,end,name,output\n".to_owned();
        for (i, n) in names.iter().enumerate() {
            let quoted = format!("\"{}\"", n.replace('"', "\"\""));
            text += &format!("/v/{i}.mp4,0,1,{quoted},=out\n");
        }
        // Read as written by hand: `'=x` is the escape of `=x`, the others are literal.
        let req = parse(Path::new("/m/j.csv"), &text, &Options::default()).unwrap();
        let read: Vec<_> = req.sources.iter().map(|s| s.clips()[0].name.clone().unwrap()).collect();
        assert_eq!(read, ["=HYPERLINK(\"x\")", "+1", "-take", "@sum", "=x", "'", "'plain", "'", "a=b"]);
        let out = write(&req);
        for cell in ["'=HYPERLINK", "'+1", "'-take", "'@sum", "'=x"] {
            assert!(out.contains(cell), "{cell} not guarded in {out}");
        }
        for line in out.lines().skip(1) {
            for cell in line.split(',') {
                let c = cell.trim_start_matches('"');
                assert!(!c.starts_with(['=', '+', '-', '@']), "unguarded cell {cell:?} in {line}");
            }
        }
        let again = parse(Path::new("/m/j.csv"), &out, &Options::default()).unwrap();
        let back: Vec<_> = again.sources.iter().map(|s| s.clips()[0].name.clone().unwrap()).collect();
        assert_eq!(back, read);
        let dirs: Vec<_> = again.sources.iter().map(|s| s.clips()[0].overrides.output_dir.clone()).collect();
        assert!(dirs.iter().all(|d| d.as_ref().is_some_and(|d| d.ends_with("=out"))), "{dirs:?}");
    }

    /// Security review 006 T064 L3: a leading tab or carriage return before `=` is guarded too
    /// (a YouTube or LosslessCut title can carry one into an export), and still round-trips.
    #[test]
    fn tab_and_cr_led_cells_are_guarded() {
        for cell in ["\t=HYPERLINK(\"x\")", "\r=1", "'\t=x"] {
            let g = guard(cell);
            assert!(g.starts_with('\''), "{cell:?} → {g:?}");
            assert_eq!(unguard(&g), cell);
        }
        assert_eq!(guard("a\t=b"), "a\t=b");
    }

    fn fit_of(req: &BatchRequest, v: usize, c: usize) -> Option<crate::fit::FitOptions> {
        let src = &req.sources[v];
        src.clips()[c].overrides.apply(&src.overrides.apply(&req.defaults)).fit
    }

    /// T035: the `fit*` columns, `fit=none`, errors by line, and a whole-video row.
    #[test]
    fn fit_columns() {
        let text = "input,start,end,fit,fit_max_size,fit_max_length,fit_allow_trim\n\
                    a.mp4,0,10,reddit-video,,,\n\
                    a.mp4,10,20,sub-50mb,40MB,5:00,true\n\
                    a.mp4,20,30,none,,,\n\
                    b.mp4,,,reddit-video,,,\n";
        let req = parse(Path::new("/m/m.csv"), text, &Options::default()).unwrap();
        let f = fit_of(&req, 0, 0).unwrap();
        assert_eq!((f.target.as_str(), f.max_size, f.allow_trim), ("reddit-video", None, false));
        let f = fit_of(&req, 0, 1).unwrap();
        assert_eq!(
            (f.target.as_str(), f.max_size, f.max_length, f.allow_trim),
            ("sub-50mb", Some(40_000_000), Some(s(300.0)), true)
        );
        assert_eq!(fit_of(&req, 0, 2), None);
        assert_eq!(req.sources[1].clips()[0].end, EndSpec::EndOfMedia, "a fit row without times is whole");
        // Inherited from the command line, and turned off by `none`.
        let cli = Options { fit: Some(crate::fit::FitOptions::default()), ..Options::default() };
        let req =
            parse(Path::new("/m/m.csv"), "input,start,end,fit\na.mp4,0,1,\na.mp4,1,2,none\n", &cli).unwrap();
        assert!(fit_of(&req, 0, 0).is_some() && fit_of(&req, 0, 1).is_none());

        let bad = "input,start,end,fit,fit_max_size,fit_max_length,fit_allow_trim\n\
                   a.mp4,0,1,none,5MB,,\n\
                   a.mp4,0,1,x,lots,,\n\
                   a.mp4,0,1,x,,never,\n\
                   a.mp4,0,1,x,,,maybe\n";
        let err = parse(Path::new("/m/m.csv"), bad, &Options::default()).unwrap_err();
        let lines: Vec<_> = err
            .iter()
            .map(|i| match i.origin {
                Origin::Line { line, .. } => line,
                _ => 0,
            })
            .collect();
        assert_eq!(lines, [2, 3, 4, 5], "{err:?}");
    }

    /// T035: a CSV and its equivalent JSON give the same requests, and fit rows round-trip.
    #[test]
    fn fit_csv_equals_json_and_round_trips() {
        let csv = "input,start,end,fit,fit_max_size,fit_max_length,fit_allow_trim\n\
                   /v/a.mp4,0,10,reddit-video,,,\n\
                   /v/a.mp4,10,20,sub-50mb,40000000,60,true\n\
                   /v/a.mp4,20,30,none,,,\n";
        let json = r#"{ "version": 1, "videos": [ { "input": "/v/a.mp4", "clips": [
            { "start": 0, "end": 10, "options": { "fit": { "target": "reddit-video" } } },
            { "start": 10, "end": 20, "options": { "fit": { "target": "sub-50mb", "max_size": "40MB", "max_length": 60, "allow_trim": true } } },
            { "start": 20, "end": 30, "options": { "fit": { "enabled": false } } } ] } ] }"#;
        let a = parse(Path::new("/m/m.csv"), csv, &Options::default()).unwrap();
        let b =
            crate::input::manifest_json::parse(Path::new("/m/m.json"), json, &Options::default()).unwrap();
        for c in 0..3 {
            assert_eq!(fit_of(&a, 0, c), fit_of(&b, 0, c), "clip {c}");
        }
        let again = parse(Path::new("/m/m.csv"), &write(&a), &Options::default()).unwrap();
        for c in 0..3 {
            assert_eq!(fit_of(&again, 0, c), fit_of(&a, 0, c), "round trip, clip {c}");
        }
    }

    /// Feature 006: timecode and frame numbers in CSV cells, the `start_timecode` column, and a
    /// write-and-read round trip.
    #[test]
    fn timecode_cells_and_start_timecode() {
        let text = "input,start,end,duration,name,start_timecode\n\
                    /v/a.mov,01:00:10:00,01:00:20:00,,x,01:00:00:00\n\
                    /v/a.mov,250f,,+150f,y,\n\
                    /v/b.mp4,00:01:00;02,end,,,none\n";
        let req = parse(Path::new("/m/j.csv"), text, &Options::default()).unwrap();
        let r = |t: &str| TimeRef::parse(t).unwrap();
        let a = &req.sources[0];
        assert_eq!(a.start_timecode, Some(StartTimecode::parse("01:00:00:00").unwrap()));
        assert_eq!(a.clips()[0].start, r("01:00:10:00"));
        assert_eq!(a.clips()[1].end, EndRef::Duration(TimeRef::Frame(150)));
        assert_eq!(req.sources[1].start_timecode, Some(StartTimecode::Ignore));

        let written = write(&req);
        assert!(written.lines().next().unwrap().ends_with(",start_timecode"), "{written}");
        let again = parse(Path::new("/m/j.csv"), &written, &Options::default()).unwrap();
        for (x, y) in req.sources.iter().zip(&again.sources) {
            assert_eq!(x.start_timecode, y.start_timecode);
            for (c, d) in x.clips().iter().zip(y.clips()) {
                assert_eq!((&c.start, &c.end, &c.name), (&d.start, &d.end, &d.name));
            }
        }
        // Without any start timecode the column isn't written (0.5.0 exports unchanged).
        let plain =
            parse(Path::new("/m/j.csv"), "input,start,end\n/v/a.mp4,1,2\n", &Options::default()).unwrap();
        assert!(!write(&plain).contains("start_timecode"));

        let clash = "input,start,end,start_timecode\n/v/a.mov,0,1,01:00:00:00\n/v/a.mov,1,2,02:00:00:00\n";
        let e = parse(Path::new("/m/j.csv"), clash, &Options::default()).unwrap_err();
        assert!(e[0].message.contains("differs"), "{e:?}");
    }

    /// T054: `chapters` and `cut_list` rows (with `cut_list_kind` and `edl_source`), paths
    /// relative to the manifest, the row's options on the video, and the writer.
    #[test]
    fn chapters_and_cut_list_rows() {
        use crate::cutlist::CutListKind;
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("cuts.edl"),
            "TITLE: t\nFCM: NON-DROP FRAME\n001  clip_A V C 00:00:01:00 00:00:02:00 01:00:00:00 01:00:01:00\n",
        )
        .unwrap();
        std::fs::write(d.path().join("yt.txt"), "0:00 Intro\n0:30 Middle\n1:00 End\n").unwrap();
        let text = "input,start,end,duration,name,mode,chapters,cut_list,cut_list_kind,edl_source\n\
                    talk.mkv,,,,,smart,all,,,\n\
                    talk2.mkv,,,,,,\"2,4-6\",,,\n\
                    a.mov,,,,,,,cuts.edl,edl,clip_A\n\
                    b.mp4,,,,,,,yt.txt,youtube,\n";
        let m = d.path().join("m.csv");
        let req = parse(&m, text, &Options::default()).unwrap();
        assert_eq!(
            req.sources[0].cuts,
            CutSource::Chapters { select: crate::cutlist::chapters::ChapterSelect::all() }
        );
        assert_eq!(req.sources[0].overrides.mode, Some(Mode::Smart), "the row's options are the video's");
        let CutSource::Chapters { select } = &req.sources[1].cuts else { panic!() };
        assert_eq!(select.numbers, vec![2..=2, 4..=6]);
        let CutSource::List(edl) = &req.sources[2].cuts else { panic!() };
        assert_eq!(
            (edl.kind, &edl.file, edl.edl_source.as_deref()),
            (CutListKind::Edl, &d.path().join("cuts.edl"), Some("clip_A"))
        );
        let CutSource::List(yt) = &req.sources[3].cuts else { panic!() };
        assert_eq!(yt.kind, CutListKind::YouTube);

        let out = write(&req);
        assert!(out.lines().next().unwrap().contains("chapters,cut_list,cut_list_kind,edl_source"), "{out}");
        let again = parse(&m, &out, &Options::default()).unwrap();
        for (a, b) in req.sources.iter().zip(&again.sources) {
            assert_eq!((&a.path, &a.cuts), (&b.path, &b.cuts));
        }
        assert_eq!(again.sources[0].clips().len(), 0);
        assert_eq!(write(&again), out, "written twice, the same");
        // Without such sources the columns aren't written.
        let plain =
            parse(Path::new("/m/j.csv"), "input,start,end\n/v/a.mp4,1,2\n", &Options::default()).unwrap();
        assert!(!write(&plain).contains("chapters"));

        // Titles survive a CSV round trip (as the JSON manifest's object in the cell).
        let titled =
            "input,chapters\na.mkv,\"{\"\"numbers\"\": \"\"2\"\", \"\"titles\"\": [\"\"Q&A\"\"]}\"\n";
        let req = parse(&m, titled, &Options::default()).unwrap();
        let CutSource::Chapters { select } = &req.sources[0].cuts else { panic!() };
        assert_eq!((select.numbers_text().as_str(), select.titles.clone()), ("2", vec!["Q&A".to_owned()]));
        let again = parse(&m, &write(&req), &Options::default()).unwrap();
        assert_eq!(again.sources[0].cuts, req.sources[0].cuts);
    }

    /// T054: a `chapters` or `cut_list` row with times, a video with both kinds of rows, and
    /// bad cells are errors with their line; errors inside the list have the list's line.
    #[test]
    fn chapters_and_cut_list_row_errors() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("bad.txt"), "0:00 Intro\n0:30 Middle\nnot a chapter\n").unwrap();
        let text = "input,start,end,name,chapters,cut_list,cut_list_kind,edl_source\n\
                    a.mkv,0:01,,,all,,,\n\
                    b.mkv,,,,all,bad.txt,,\n\
                    c.mkv,,,,some,,,\n\
                    d.mkv,0:01,0:02,,,,,\n\
                    d.mkv,,,,all,,,\n\
                    e.mkv,,,,,bad.txt,premiere,\n\
                    f.mkv,,,,,bad.txt,clips,A\n\
                    g.mkv,,,,,,youtube,\n\
                    h.mkv,,,,,bad.txt,youtube,\n";
        let m = d.path().join("m.csv");
        let err = parse(&m, text, &Options::default()).unwrap_err();
        let at = |line: usize| {
            err.iter()
                .filter(|i| matches!(&i.origin, Origin::Line { file, line: l } if file == &m && *l == line))
                .map(|i| i.message.clone())
                .collect::<Vec<_>>()
        };
        assert!(at(2).iter().any(|m| m.contains("leave start, end, duration and name empty")), "{err:?}");
        assert!(at(3).iter().any(|m| m.contains("only one of chapters or cut_list")), "{err:?}");
        assert!(at(4).iter().any(|m| m.contains("chapter selection")), "{err:?}");
        assert!(at(6).iter().any(|m| m.contains("either clips, chapters or a cut list")), "{err:?}");
        assert!(at(7).iter().any(|m| m.contains("unknown cut-list kind")), "{err:?}");
        assert!(at(8).iter().any(|m| m.contains("edl_source applies only to an EDL")), "{err:?}");
        assert!(at(9).iter().any(|m| m.contains("cut_list_kind needs a cut_list")), "{err:?}");
        let list = d.path().join("bad.txt");
        assert!(
            err.iter().any(|i| matches!(&i.origin, Origin::Line { file, line: 3 } if file == &list)),
            "an error inside the list has its own line: {err:?}"
        );
    }

    /// T054: a clip's `from` cell (the JSON of its origin) reads and writes unchanged.
    #[test]
    fn from_cells_round_trip() {
        let from = r#"{"kind":"edl_event","file":"/w/cuts.edl","line":6,"event":2,"reel":"TST","clip_name":"clip_B","transition":{"kind":"dissolve","frames":10}}"#;
        let cell = format!("\"{}\"", from.replace('"', "\"\""));
        let text =
            format!("input,start,end,name,from\n/v/a.mov,0:01,0:02,clip_B,{cell}\n/v/a.mov,0:03,0:04,,\n");
        let req = parse(Path::new("/m/j.csv"), &text, &Options::default()).unwrap();
        let c = req.sources[0].clips();
        let f = c[0].from.as_ref().unwrap();
        assert!(matches!(&f.origin, Origin::EdlEvent { event: 2, .. }), "{f:?}");
        assert_eq!(f.transition, Some(crate::cutlist::EntryNote::Dissolve { frames: 10 }));
        assert_eq!(c[1].from, None);
        let again = parse(Path::new("/m/j.csv"), &write(&req), &Options::default()).unwrap();
        assert_eq!(again.sources[0].clips()[0].from, c[0].from);
        assert_eq!(again.sources[0].clips()[1].from, None);
        let bad = "input,start,end,from\n/v/a.mov,0:01,0:02,{nope\n";
        let e = parse(Path::new("/m/j.csv"), bad, &Options::default()).unwrap_err();
        assert!(e[0].message.starts_with("from:"), "{e:?}");
    }
}
