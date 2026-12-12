//! JSON batch manifests (contracts/manifest.schema.json). Syntax and type errors are reported by
//! line:column; semantic errors (times, end+duration, …) by JSON path. All problems at once.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cutlist::CutListKind;
use crate::cutlist::chapters::ChapterSelect;
use crate::plan::{Issue, Severity};
use crate::request::{
    BatchRequest, ClipFrom, ClipRequest, CutSource, Options, Origin, PartialOptions, SourceRequest,
    StartTimecode,
};
use crate::time::{EndRef, TimeRef, Ts};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    version: u32,
    #[serde(default)]
    defaults: PartialOptions,
    videos: Vec<RawVideo>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVideo {
    input: PathBuf,
    #[serde(default)]
    options: PartialOptions,
    /// May be left out when upscaling is on for the video: the whole file is one job.
    #[serde(default)]
    clips: Option<Vec<RawClip>>,
    /// Count timecode from this label, or `none` (feature 006).
    #[serde(default)]
    start_timecode: Option<String>,
    /// One clip per chapter: `"all"` or `{numbers, titles}` (feature 006). Read as a value so a
    /// wrong one is reported at its JSON path.
    #[serde(default)]
    chapters: Option<Value>,
    /// One clip per entry of a cut-list file (feature 006).
    #[serde(default)]
    cut_list: Option<RawCutList>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCutList {
    path: PathBuf,
    /// As `--list-kind`; `auto` when left out.
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    edl_source: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClip {
    start: Value,
    #[serde(default)]
    end: Option<Value>,
    #[serde(default)]
    duration: Option<Value>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    options: PartialOptions,
    /// Where an imported clip came from (informational, feature 006).
    #[serde(default)]
    from: Option<ClipFrom>,
}

/// Reads and parses a manifest; `cli` supplies defaults below the manifest's own. Any cut list
/// it names is read.
pub fn load(path: &Path, cli: &Options) -> Result<BatchRequest, Vec<Issue>> {
    load_with(path, cli, &super::any_cut_list)
}

/// [`load`], reading only the cut lists `policy` allows.
pub fn load_with(
    path: &Path,
    cli: &Options,
    policy: super::CutListPolicy,
) -> Result<BatchRequest, Vec<Issue>> {
    match super::read_capped(path)
        .and_then(|b| String::from_utf8(b).map_err(|_| "not valid UTF-8 text".into()))
    {
        Ok(text) => parse_with(path, &text, cli, policy),
        Err(e) => Err(vec![issue(path, "", format!("cannot read manifest: {e}"))]),
    }
}

/// Parses an in-memory manifest (the desktop app's queue). Relative paths resolve against `base`.
/// The queue holds explicit clips only: a `cut_list` in it is refused unread.
pub fn from_value(base: &Path, value: &Value, defaults: &Options) -> Result<BatchRequest, Vec<Issue>> {
    let refuse = |_: &Path| -> Result<PathBuf, String> {
        Err("a cut list can't be read from here; import it instead".to_owned())
    };
    parse_with(&base.join("queue.json"), &value.to_string(), defaults, &refuse)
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
    let raw: RawManifest = serde_json::from_str(text).map_err(|e| {
        vec![Issue {
            severity: Severity::Error,
            code: crate::error::IssueCode::InvalidInput,
            origin: Origin::Line { file: path.to_path_buf(), line: e.line() },
            message: format!("{e}"),
            detail: None,
        }]
    })?;
    let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut issues = Vec::new();
    if raw.version != 1 {
        issues.push(issue(
            path,
            "version",
            format!("unsupported manifest version {} (expected 1)", raw.version),
        ));
    }
    if raw.videos.is_empty() {
        issues.push(issue(path, "videos", "the manifest lists no videos".into()));
    }
    let defaults = resolve_dirs(&raw.defaults, &base).apply(cli);
    // The manifest's own containers, to reject one that cannot hold an upscaled job; a container
    // from the command line is only warned about by the planner (it may suit the plain clips).
    let own = raw.defaults.apply(&Options { container: None, ..cli.clone() });
    let mut container_issues = std::collections::BTreeSet::new();
    let mut sources = Vec::new();
    for (vi, v) in raw.videos.into_iter().enumerate() {
        let vpath = format!("videos[{vi}]");
        let video_own = v.options.apply(&own);
        let start_timecode = match v.start_timecode.as_deref().map(StartTimecode::parse) {
            None => None,
            Some(Ok(t)) => Some(t),
            Some(Err(m)) => {
                issues.push(issue(path, &format!("{vpath}.start_timecode"), m));
                None
            }
        };
        let source = |cuts| SourceRequest {
            path: resolve(&base, &v.input),
            cuts,
            start_timecode: start_timecode.clone(),
            overrides: resolve_dirs(&v.options, &base),
            origin: Origin::JsonPath { file: path.to_path_buf(), path: format!("{vpath}.input") },
        };
        // A video's clips come from exactly one of `clips`, `chapters` or `cut_list` (feature 006).
        let given = [v.clips.is_some(), v.chapters.is_some(), v.cut_list.is_some()];
        if given.iter().filter(|g| **g).count() > 1 {
            issues.push(issue(path, &vpath, "give only one of clips, chapters or cut_list".into()));
            continue;
        }
        if let Some(c) = &v.chapters {
            match chapter_select(c, &vpath) {
                Ok(select) => sources.push(source(CutSource::Chapters { select })),
                Err((at, m)) => issues.push(issue(path, &at, m)),
            }
            continue;
        }
        if let Some(l) = &v.cut_list {
            match cut_list(path, &base, l, &vpath, policy) {
                Ok(cuts) => sources.push(source(cuts)),
                Err(mut e) => issues.append(&mut e),
            }
            continue;
        }
        // A video without clips is one whole-video job when upscaling, GIF export or a fit is on.
        let on = v.options.apply(&defaults);
        let whole = v.clips.is_none() && (on.upscale.is_some() || on.gif.is_some() || on.fit.is_some());
        let raw_clips = match v.clips {
            Some(c) if c.is_empty() => {
                issues.push(issue(path, &format!("{vpath}.clips"), "no clips for this video".into()));
                c
            }
            Some(c) => c,
            None if whole => Vec::new(),
            None => {
                issues.push(issue(
                    path,
                    &vpath,
                    "no clips for this video (list clips, chapters or a cut_list, or turn upscaling, GIF export or a fit on to process the whole video)"
                        .into(),
                ));
                Vec::new()
            }
        };
        let mut clips = Vec::new();
        if whole {
            check_container(&video_own, &v.options, &raw.defaults, &vpath, &mut container_issues);
            clips.push(ClipRequest {
                start: Ts::ZERO.into(),
                end: EndRef::EndOfMedia,
                name: None,
                overrides: PartialOptions::default(),
                origin: Origin::JsonPath { file: path.to_path_buf(), path: vpath.clone() },
                from: None,
            });
        }
        for (ci, c) in raw_clips.into_iter().enumerate() {
            let cpath = format!("{vpath}.clips[{ci}]");
            let clip_own = c.options.apply(&video_own);
            if c.options.container.is_some() {
                check_container(
                    &clip_own,
                    &c.options,
                    &PartialOptions::default(),
                    &cpath,
                    &mut container_issues,
                );
            } else {
                check_container(&clip_own, &v.options, &raw.defaults, &vpath, &mut container_issues);
            }
            match clip(path, &cpath, c, &base) {
                Ok(c) => clips.push(c),
                Err(mut e) => issues.append(&mut e),
            }
        }
        sources.push(source(CutSource::Clips(clips)));
    }
    issues.extend(container_issues.into_iter().map(|(jpath, ext)| {
        issue(path, &jpath, format!("upscaled outputs are always .mp4; container \"{ext}\" cannot be used"))
    }));
    if issues.is_empty() { Ok(BatchRequest { defaults, sources }) } else { Err(issues) }
}

/// Records a non-mp4 container that the manifest sets for an upscaled job, at the options object
/// that set it (`level` for a video or clip, else the manifest defaults).
fn check_container(
    resolved: &Options,
    level: &PartialOptions,
    defaults: &PartialOptions,
    level_path: &str,
    found: &mut std::collections::BTreeSet<(String, String)>,
) {
    let Some(ext) = resolved.container.as_deref() else { return };
    // A GIF job's `format` decides its container (contracts/manifest-gif.md).
    if resolved.upscale.is_none() || resolved.gif.is_some() || ext.eq_ignore_ascii_case("mp4") {
        return;
    }
    let at = if level.container.is_some() {
        format!("{level_path}.options.container")
    } else if defaults.container.is_some() {
        "defaults.container".to_owned()
    } else {
        return;
    };
    found.insert((at, ext.to_owned()));
}

fn clip(file: &Path, jpath: &str, c: RawClip, base: &Path) -> Result<ClipRequest, Vec<Issue>> {
    let mut issues = Vec::new();
    let start = time(&c.start).map_err(|m| issues.push(issue(file, &format!("{jpath}.start"), m))).ok();
    let end = match (&c.end, &c.duration) {
        (Some(_), Some(_)) => {
            issues.push(issue(file, jpath, "give either end or duration, not both".into()));
            None
        }
        (Some(e), None) => {
            end_value(e).map_err(|m| issues.push(issue(file, &format!("{jpath}.end"), m))).ok()
        }
        (None, Some(d)) => duration_value(d)
            .map(EndRef::Duration)
            .map_err(|m| issues.push(issue(file, &format!("{jpath}.duration"), m)))
            .ok(),
        (None, None) => Some(EndRef::EndOfMedia),
    };
    match (start, end) {
        (Some(start), Some(end)) if issues.is_empty() => Ok(ClipRequest {
            start,
            end,
            name: c.name.filter(|n| !n.trim().is_empty()),
            overrides: resolve_dirs(&c.options, base),
            origin: Origin::JsonPath { file: file.to_path_buf(), path: jpath.to_owned() },
            from: c.from,
        }),
        _ => Err(issues),
    }
}

/// A video's `chapters`: `"all"`, or `{"numbers": "2,4-6", "titles": [..]}`. `Err` holds the
/// JSON path of the wrong part and why.
pub(super) fn chapter_select(v: &Value, vpath: &str) -> Result<ChapterSelect, (String, String)> {
    let at = format!("{vpath}.chapters");
    let shape =
        || (at.clone(), r#"chapters must be "all" or {"numbers": "2,4-6", "titles": [...]}"#.to_owned());
    let obj = match v {
        Value::String(s) if s.trim().eq_ignore_ascii_case("all") => return Ok(ChapterSelect::all()),
        Value::Object(o) => o,
        _ => return Err(shape()),
    };
    if let Some(k) = obj.keys().find(|k| *k != "numbers" && *k != "titles") {
        return Err((at.clone(), format!("unknown field `{k}` in chapters (expected numbers, titles)")));
    }
    let numbers = match obj.get("numbers") {
        None => Vec::new(),
        Some(Value::String(s)) => {
            ChapterSelect::parse_numbers(s).map_err(|m| (format!("{at}.numbers"), m))?
        }
        Some(_) => return Err((format!("{at}.numbers"), "numbers must be a string like \"2,4-6\"".into())),
    };
    let titles = match obj.get("titles") {
        None => Vec::new(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|t| match t.as_str().map(str::trim) {
                Some(t) if !t.is_empty() => Ok(t.to_owned()),
                _ => Err((format!("{at}.titles"), "titles must be non-empty strings".to_owned())),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err((format!("{at}.titles"), "titles must be a list of strings".into())),
    };
    Ok(ChapterSelect { numbers, titles })
}

/// A video's `cut_list`: the file (relative to the manifest), read if `policy` allows it, and
/// parsed whole now (FR-012). Its own errors carry its lines.
fn cut_list(
    file: &Path,
    base: &Path,
    l: &RawCutList,
    vpath: &str,
    policy: super::CutListPolicy,
) -> Result<CutSource, Vec<Issue>> {
    let at = |field: &str| format!("{vpath}.cut_list.{field}");
    let kind = match l.kind.as_deref().map(str::trim) {
        None => None,
        Some(k) if k.eq_ignore_ascii_case("auto") => None,
        Some(k) => match serde_json::from_value::<CutListKind>(Value::String(k.to_ascii_lowercase())) {
            Ok(k) => Some(k),
            Err(_) => {
                return Err(vec![issue(
                    file,
                    &at("kind"),
                    format!(
                        "unknown cut-list kind \"{k}\" (expected auto, clips, youtube, edl, losslesscut or losslesscut-frames)"
                    ),
                )]);
            }
        },
    };
    let edl_source = l.edl_source.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let not_edl = "edl_source applies only to an EDL";
    if edl_source.is_some() && kind.is_some_and(|k| k != CutListKind::Edl) {
        return Err(vec![issue(file, &at("edl_source"), not_edl.into())]);
    }
    // The policy says which path to read: the desktop's checked, canonical one (no swap between
    // the check and the read).
    let list = policy(&resolve(base, &l.path)).map_err(|m| vec![issue(file, &at("path"), m)])?;
    let cuts = crate::cutlist::load(&list, kind, edl_source)?;
    if edl_source.is_some() && !matches!(&cuts, CutSource::List(c) if c.kind == CutListKind::Edl) {
        return Err(vec![issue(file, &at("edl_source"), format!("{not_edl}; {} isn't one", list.display()))]);
    }
    Ok(cuts)
}

/// A position: seconds (number) or the time grammar (string: clock time, timecode or `Nf`). No
/// `+` (that means a duration).
fn time(v: &Value) -> Result<TimeRef, String> {
    match v {
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.is_finite() && f >= 0.0 => Ok(TimeRef::Clock(Ts::from_secs_f64(f))),
            _ => Err(format!("invalid time {n}")),
        },
        Value::String(s) => TimeRef::parse(s).map_err(|e| e.to_string()),
        other => Err(format!("expected a time (number of seconds or string), got {other}")),
    }
}

/// `end`: a number is a position; a string follows the CLI/CSV grammar (`end`, `+DURATION`, time).
fn end_value(v: &Value) -> Result<EndRef, String> {
    match v {
        Value::String(s) => EndRef::parse(s).map_err(|e| e.to_string()),
        other => time(other).map(EndRef::At),
    }
}

/// `duration`: a length; a leading `+` is optional (as in CSV).
fn duration_value(v: &Value) -> Result<TimeRef, String> {
    match v {
        Value::String(s) => TimeRef::parse(s.strip_prefix('+').unwrap_or(s)).map_err(|e| e.to_string()),
        other => time(other),
    }
}

fn issue(file: &Path, jpath: &str, message: String) -> Issue {
    Issue {
        severity: Severity::Error,
        code: crate::error::IssueCode::InvalidInput,
        origin: Origin::JsonPath { file: file.to_path_buf(), path: jpath.to_owned() },
        message,
        detail: None,
    }
}

fn resolve(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { base.join(p) }
}

/// Relative output folders in a manifest are relative to the manifest file.
fn resolve_dirs(o: &PartialOptions, base: &Path) -> PartialOptions {
    PartialOptions { output_dir: o.output_dir.as_deref().map(|d| resolve(base, d)), ..o.clone() }
}

// ---------------------------------------------------------------------------------------------
// Writer (GUI "export queue as manifest")

#[derive(Serialize)]
struct OutManifest<'a> {
    version: u32,
    defaults: &'a PartialOptions,
    videos: Vec<OutVideo<'a>>,
}

#[derive(Serialize)]
struct OutVideo<'a> {
    #[serde(serialize_with = "crate::pathser::path")]
    input: &'a Path,
    #[serde(skip_serializing_if = "is_empty")]
    options: &'a PartialOptions,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_timecode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chapters: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut_list: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clips: Option<Vec<Value>>,
}

fn is_empty(o: &&PartialOptions) -> bool {
    **o == PartialOptions::default()
}

/// Writes a manifest. Times are written as `HH:MM:SS.mmm` strings when exact to the millisecond,
/// otherwise as seconds, so a parse → write → parse round trip is lossless.
pub fn write(req: &BatchRequest, defaults: &PartialOptions) -> String {
    let videos = req
        .sources
        .iter()
        .map(|s| OutVideo {
            input: &s.path,
            options: &s.overrides,
            start_timecode: s.start_timecode.as_ref().map(StartTimecode::written),
            chapters: match &s.cuts {
                CutSource::Chapters { select } => Some(chapters_value(select)),
                _ => None,
            },
            cut_list: match &s.cuts {
                CutSource::List(l) => Some(cut_list_value(l)),
                _ => None,
            },
            clips: matches!(s.cuts, CutSource::Clips(_)).then(|| {
                s.clips()
                    .iter()
                    .map(|c| {
                        let mut m = serde_json::Map::new();
                        m.insert("start".into(), time_ref_value(&c.start));
                        match &c.end {
                            EndRef::At(t) => {
                                m.insert("end".into(), time_ref_value(t));
                            }
                            EndRef::Duration(d) => {
                                m.insert("duration".into(), time_ref_value(d));
                            }
                            EndRef::EndOfMedia => {
                                m.insert("end".into(), Value::String("end".into()));
                            }
                        }
                        if let Some(n) = &c.name {
                            m.insert("name".into(), Value::String(n.clone()));
                        }
                        if c.overrides != PartialOptions::default() {
                            m.insert(
                                "options".into(),
                                serde_json::to_value(&c.overrides).unwrap_or_default(),
                            );
                        }
                        if let Some(f) = &c.from {
                            m.insert("from".into(), serde_json::to_value(f).unwrap_or_default());
                        }
                        Value::Object(m)
                    })
                    .collect()
            }),
        })
        .collect();
    let doc = OutManifest { version: 1, defaults, videos };
    serde_json::to_string_pretty(&doc).expect("manifest serializes") + "\n"
}

/// A video's `chapters` as the reader takes it.
pub(super) fn chapters_value(select: &ChapterSelect) -> Value {
    if select.is_all() {
        return Value::String("all".into());
    }
    let mut m = serde_json::Map::new();
    if !select.numbers.is_empty() {
        m.insert("numbers".into(), Value::String(select.numbers_text()));
    }
    if !select.titles.is_empty() {
        m.insert("titles".into(), serde_json::json!(select.titles));
    }
    Value::Object(m)
}

/// A video's `cut_list`: the file's absolute path, its kind as read, and the EDL source.
fn cut_list_value(l: &crate::cutlist::CutList) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("path".into(), Value::String(l.file.to_string_lossy().into_owned()));
    m.insert("kind".into(), Value::String(l.kind.as_str().into()));
    if let Some(s) = &l.edl_source {
        m.insert("edl_source".into(), Value::String(s.clone()));
    }
    Value::Object(m)
}

pub(crate) fn time_value(t: Ts) -> Value {
    if t.as_micros() % 1000 == 0 { Value::String(t.display()) } else { serde_json::json!(t.as_secs_f64()) }
}

/// A position for a written manifest: a clock time as [`time_value`], timecode and frame
/// numbers as the user wrote them (feature 006).
pub(crate) fn time_ref_value(t: &TimeRef) -> Value {
    match (t.as_clock(), t.written()) {
        (Some(ts), _) => time_value(ts),
        (None, Some(text)) => Value::String(text),
        (None, None) => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::Mode;
    use crate::time::EndSpec;

    fn s(x: f64) -> Ts {
        Ts::from_secs_f64(x)
    }

    const GOOD: &str = r#"{
      "version": 1,
      "defaults": { "mode": "fast", "output_dir": "clips" },
      "videos": [
        { "input": "match12.mkv", "clips": [ { "start": "0:45", "end": "1:10", "name": "opening goal" } ] },
        { "input": "/abs/match13.mp4", "options": { "mode": "accurate" },
          "clips": [ { "start": 30, "duration": 12.5 }, { "start": "12:00", "end": "end",
                       "options": { "container": "mkv" } } ] }
      ]
    }"#;

    #[test]
    fn parses_and_layers_options() {
        let req = parse(Path::new("/m/jobs.json"), GOOD, &Options::default()).unwrap();
        assert_eq!(req.defaults.output_dir.as_deref(), Some(Path::new("/m/clips")));
        assert_eq!(req.sources[0].path, PathBuf::from("/m/match12.mkv"));
        assert_eq!(req.sources[1].path, PathBuf::from("/abs/match13.mp4"));
        let c = &req.sources[0].clips()[0];
        assert_eq!(
            (&c.start, &c.end, c.name.as_deref()),
            (&s(45.0).into(), &EndSpec::At(s(70.0)).into(), Some("opening goal"))
        );
        assert_eq!(req.sources[1].clips()[0].end, EndSpec::Duration(s(12.5)));
        assert_eq!(req.sources[1].clips()[1].end, EndSpec::EndOfMedia);
        let resolved =
            req.sources[1].clips()[1].overrides.apply(&req.sources[1].overrides.apply(&req.defaults));
        assert_eq!((resolved.mode, resolved.container.as_deref()), (Mode::Accurate, Some("mkv")));
    }

    #[test]
    fn cli_options_are_defaults_below_the_manifest() {
        let cli = Options { mode: Mode::Accurate, container: Some("mov".into()), ..Options::default() };
        let req = parse(Path::new("/m/jobs.json"), GOOD, &cli).unwrap();
        assert_eq!(req.defaults.mode, Mode::Fast, "manifest defaults win over CLI flags");
        assert_eq!(req.defaults.container.as_deref(), Some("mov"), "CLI fills what the manifest leaves open");
    }

    #[test]
    fn syntax_errors_have_line_numbers() {
        let err = parse(Path::new("j.json"), "{\n \"version\": 1,\n \"videos\": [ }", &Options::default())
            .unwrap_err();
        assert!(matches!(err[0].origin, Origin::Line { line: 3, .. }), "{:?}", err[0]);
        let err = parse(Path::new("j.json"), r#"{"version":1,"videos":[],"bogus":1}"#, &Options::default())
            .unwrap_err();
        assert!(err[0].message.contains("unknown field `bogus`"), "{}", err[0].message);
    }

    #[test]
    fn semantic_errors_have_json_paths_and_are_all_reported() {
        let text = r#"{"version":1,"videos":[
            {"input":"a.mp4","clips":[{"start":"1:7x","end":"0:10"},{"start":1,"end":2,"duration":3}]},
            {"input":"b.mp4","clips":[{"start":-1},{"start":"0:01","duration":"abc"}]},
            {"input":"c.mp4","clips":[]}]}"#;
        let err = parse(Path::new("j.json"), text, &Options::default()).unwrap_err();
        let paths: Vec<String> = err
            .iter()
            .map(|i| match &i.origin {
                Origin::JsonPath { path, .. } => path.clone(),
                o => format!("{o:?}"),
            })
            .collect();
        assert_eq!(
            paths,
            [
                "videos[0].clips[0].start",
                "videos[0].clips[1]",
                "videos[1].clips[0].start",
                "videos[1].clips[1].duration",
                "videos[2].clips",
            ]
        );
    }

    fn resolved(req: &BatchRequest, v: usize, c: usize) -> Options {
        let src = &req.sources[v];
        src.clips()[c].overrides.apply(&src.overrides.apply(&req.defaults))
    }

    fn paths(err: &[Issue]) -> Vec<String> {
        err.iter()
            .map(|i| match &i.origin {
                Origin::JsonPath { path, .. } => path.clone(),
                o => format!("{o:?}"),
            })
            .collect()
    }

    /// The quickstart manifest: `upscale` at every level, whole videos without `clips` (T075).
    #[test]
    fn upscale_at_every_level_and_whole_videos() {
        let text = r#"{ "version": 1, "defaults": { "upscale": {} },
          "videos": [ { "input": "low.mp4" },
                      { "input": "land.mp4", "options": { "upscale": { "preset": "reddit-916" } },
                        "clips": [ { "start": 1, "end": 5, "name": "pan" },
                                   { "start": 6, "options": { "upscale": { "tier": "cpu" } } },
                                   { "start": 7, "options": { "upscale": { "enabled": false } } } ] },
                      { "input": "slides.mp4", "options": { "upscale": { "reframe": "blur", "tier": "cpu" } } } ] }"#;
        let req = parse(Path::new("/m/m.json"), text, &Options::default()).unwrap();
        let whole = &req.sources[0].clips();
        assert_eq!(whole.len(), 1);
        assert_eq!((&whole[0].start, &whole[0].end), (&Ts::ZERO.into(), &EndRef::EndOfMedia));
        assert_eq!(resolved(&req, 0, 0).upscale.unwrap().preset, "phone-fill");
        let pan = resolved(&req, 1, 0).upscale.unwrap();
        assert_eq!(pan.preset, "reddit-916");
        let cpu = resolved(&req, 1, 1).upscale.unwrap();
        assert_eq!((cpu.preset.as_str(), cpu.tier), ("reddit-916", crate::upscale::TierChoice::Cpu));
        assert_eq!(resolved(&req, 1, 2).upscale, None, "enabled:false at the clip");
        let slides = resolved(&req, 2, 0).upscale.unwrap();
        assert_eq!(
            (slides.reframe, slides.tier),
            (crate::upscale::Reframe::Blur, crate::upscale::TierChoice::Cpu)
        );
    }

    #[test]
    fn a_video_without_clips_needs_upscaling() {
        let text = r#"{"version":1,"videos":[
            {"input":"a.mp4"},
            {"input":"b.mp4","options":{"upscale":{"enabled":false}}},
            {"input":"c.mp4","options":{"upscale":{}}},
            {"input":"d.mp4","clips":[]}]}"#;
        let err = parse(Path::new("j.json"), text, &Options::default()).unwrap_err();
        assert_eq!(paths(&err), ["videos[0]", "videos[1]", "videos[3].clips"]);
        assert!(err[0].message.contains("turn upscaling, GIF export or a fit on"), "{}", err[0].message);
        // Turned on from the command line (`batch --upscale`), a bare video is whole-file.
        let cli = Options { upscale: Some(crate::upscale::UpscaleOptions::default()), ..Options::default() };
        let req = parse(Path::new("j.json"), r#"{"version":1,"videos":[{"input":"a.mp4"}]}"#, &cli).unwrap();
        assert_eq!(req.sources[0].clips()[0].end, EndSpec::EndOfMedia);
    }

    #[test]
    fn upscaled_jobs_reject_a_manifest_container_other_than_mp4() {
        let text = r#"{"version":1,"defaults":{"container":"mkv"},"videos":[
            {"input":"a.mp4","clips":[{"start":0,"end":1}]},
            {"input":"b.mp4","options":{"upscale":{}}},
            {"input":"c.mp4","options":{"upscale":{}},"clips":[{"start":0,"end":1,"options":{"container":"webm"}},
                                                         {"start":1,"end":2,"options":{"container":"MP4"}}]},
            {"input":"d.mp4","options":{"upscale":{},"container":"mov"}}]}"#;
        let err = parse(Path::new("j.json"), text, &Options::default()).unwrap_err();
        assert_eq!(
            paths(&err),
            ["defaults.container", "videos[2].clips[0].options.container", "videos[3].options.container"]
        );
        assert!(err[0].message.contains("always .mp4"), "{}", err[0].message);
        // A container from the command line is left to the planner (it may suit plain clips).
        let cli = Options { container: Some("mkv".into()), ..Options::default() };
        let ok = r#"{"version":1,"videos":[{"input":"a.mp4","clips":[{"start":0,"end":1}]},
                                            {"input":"b.mp4","options":{"upscale":{}}}]}"#;
        assert!(parse(Path::new("j.json"), ok, &cli).is_ok());
    }

    #[test]
    fn container_check_skips_jobs_that_are_not_upscaled() {
        // A video-level mkv is fine for its plain clip; the whole video with mkv is not.
        let text = r#"{"version":1,"videos":[
            {"input":"a.mp4","options":{"container":"mkv","upscale":{}},
             "clips":[{"start":0,"end":1,"options":{"upscale":{"enabled":false}}}]},
            {"input":"b.mp4","options":{"container":"mkv","upscale":{}}}]}"#;
        let err = parse(Path::new("j.json"), text, &Options::default()).unwrap_err();
        assert_eq!(paths(&err), ["videos[1].options.container"]);
    }

    #[test]
    fn unknown_upscale_fields_are_rejected() {
        let text = r#"{"version":1,"videos":[{"input":"a.mp4","options":{"upscale":{"scale":2}}}]}"#;
        let err = parse(Path::new("j.json"), text, &Options::default()).unwrap_err();
        assert!(err[0].message.contains("unknown field `scale`"), "{}", err[0].message);
    }

    /// T059: `gif` at every level, layering, `enabled:false`, whole videos, containers ignored,
    /// chained with `upscale`, unknown keys, and the writer.
    #[test]
    fn gif_at_every_level() {
        let text = r#"{ "version": 1,
            "defaults": { "gif": { "target": "reddit-post", "shape": "4:5", "framing": "smart" } },
            "videos": [
              { "input": "game.mkv", "clips": [
                  { "start": 62, "end": 69 },
                  { "start": 130, "end": 134, "options": { "gif": { "target": "reddit-comment", "allow_trim": true } } },
                  { "start": 180, "end": 200, "options": { "gif": { "format": "mp4" } } },
                  { "start": 210, "end": 212, "options": { "gif": { "enabled": false } } } ] },
              { "input": "clip.mp4", "options": { "gif": { "budget": { "soft": 5000000 }, "loop": 3 }, "container": "mkv" } },
              { "input": "up.mp4", "options": { "upscale": {}, "gif": {}, "container": "mkv" } } ] }"#;
        let req = parse(Path::new("/m/jobs.json"), text, &Options::default()).unwrap();
        let g = |v, c| resolved(&req, v, c).gif;
        let first = g(0, 0).unwrap();
        assert_eq!((first.target.as_str(), first.shape), ("reddit-post", crate::gif::Shape::Feed));
        let comment = g(0, 1).unwrap();
        assert_eq!(
            (comment.target.as_str(), comment.allow_trim, comment.shape),
            ("reddit-comment", true, crate::gif::Shape::Feed)
        );
        assert_eq!(g(0, 2).unwrap().format, crate::gif::Format::Mp4);
        assert_eq!(g(0, 3), None, "enabled:false at the clip");
        // No clips and GIF on: one whole-video job; its container is ignored (format decides).
        assert_eq!(req.sources[1].clips().len(), 1, "a whole-video GIF job");
        let whole = g(1, 0).unwrap();
        assert_eq!(
            (whole.budget.and_then(|b| b.soft), whole.loop_count),
            (Some(5_000_000), crate::gif::LoopCount::Plays(3))
        );
        // GIF together with upscale is one chained job.
        let chained = resolved(&req, 2, 0);
        assert!(chained.upscale.is_some() && chained.gif.is_some(), "{chained:?}");

        let bad = r#"{"version":1,"videos":[{"input":"a.mp4","options":{"gif":{"colors":64}}}]}"#;
        let err = parse(Path::new("j.json"), bad, &Options::default()).unwrap_err();
        assert!(err[0].message.contains("unknown field `colors`"), "{}", err[0].message);

        let again =
            parse(Path::new("/m/jobs.json"), &write(&req, &PartialOptions::default()), &Options::default())
                .unwrap();
        for (a, b) in req.sources.iter().zip(&again.sources) {
            assert_eq!(a.overrides, b.overrides);
            assert_eq!(
                a.clips().iter().map(|c| &c.overrides).collect::<Vec<_>>(),
                b.clips().iter().map(|c| &c.overrides).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn write_then_parse_round_trips() {
        let req = parse(Path::new("/m/jobs.json"), GOOD, &Options::default()).unwrap();
        let text = write(&req, &PartialOptions::default());
        let again = parse(Path::new("/m/jobs.json"), &text, &Options::default()).unwrap();
        for (a, b) in req.sources.iter().zip(&again.sources) {
            assert_eq!(a.path, b.path);
            assert_eq!(a.overrides, b.overrides);
            for (x, y) in a.clips().iter().zip(b.clips()) {
                assert_eq!(
                    (&x.start, &x.end, &x.name, &x.overrides),
                    (&y.start, &y.end, &y.name, &y.overrides)
                );
            }
        }
        let odd = Ts::from_micros(1_234_567);
        assert_eq!(time_value(odd), serde_json::json!(1.234567));
    }

    /// T035: `fit` at every level, with `enabled: false`, sizes as text or a number, and whole
    /// videos; unknown keys are refused.
    #[test]
    fn fit_at_every_level() {
        let text = r#"{ "version": 1, "defaults": { "fit": { "target": "reddit-video" } },
          "videos": [ { "input": "talk.mp4", "clips": [
                          { "start": 10, "end": 190 },
                          { "start": 300, "end": 1500, "options": { "fit": { "allow_trim": true } } },
                          { "start": 1800, "end": 1860, "options": { "fit": { "target": "sub-50mb", "max_size": "40MB" } } },
                          { "start": 2400, "end": 2460, "options": { "fit": { "max_size": 8000000, "max_length": "1:00" } } },
                          { "start": 2500, "end": 2560, "options": { "fit": { "enabled": false } } } ] },
                      { "input": "whole.mp4" } ] }"#;
        let req = parse(Path::new("/m/m.json"), text, &Options::default()).unwrap();
        let fit = |c: usize| resolved(&req, 0, c).fit;
        let f = fit(0).unwrap();
        assert_eq!((f.target.as_str(), f.max_size, f.allow_trim), ("reddit-video", None, false));
        assert!(fit(1).unwrap().allow_trim);
        let f = fit(2).unwrap();
        assert_eq!((f.target.as_str(), f.max_size), ("sub-50mb", Some(40_000_000)));
        let f = fit(3).unwrap();
        assert_eq!((f.max_size, f.max_length), (Some(8_000_000), Some(Ts::from_secs_f64(60.0))));
        assert_eq!(fit(4), None, "enabled:false at the clip");
        let whole = &req.sources[1].clips();
        assert_eq!((whole.len(), &whole[0].end), (1, &EndRef::EndOfMedia), "a fit makes a whole-video job");

        let bad = r#"{ "version": 1, "videos": [ { "input": "a.mp4",
          "clips": [ { "start": 1, "end": 2, "options": { "fit": { "target": "x", "colour": 3 } } } ] } ] }"#;
        let err = parse(Path::new("/m/m.json"), bad, &Options::default()).unwrap_err();
        assert!(err.iter().any(|i| i.message.contains("colour")), "{err:?}");
    }

    /// Feature 006: timecode and frame numbers in JSON manifests, `start_timecode` per video,
    /// and a write-and-read round trip.
    #[test]
    fn timecode_cells_and_start_timecode() {
        let text = r#"{"version":1,"videos":[
            {"input":"a.mov","start_timecode":"01:00:00:00",
             "clips":[{"start":"01:00:10:00","end":"01:00:20:00"},{"start":"250f","duration":"+150f"},
                      {"start":12.5,"duration":"00:00:02:00"}]},
            {"input":"b.mp4","start_timecode":"none","clips":[{"start":"00:01:00;02","end":"end"}]}]}"#;
        let req = parse(Path::new("/m/j.json"), text, &Options::default()).unwrap();
        let r = |t: &str| TimeRef::parse(t).unwrap();
        let a = &req.sources[0];
        assert_eq!(a.start_timecode, Some(StartTimecode::parse("01:00:00:00").unwrap()));
        assert_eq!(
            (&a.clips()[0].start, &a.clips()[0].end),
            (&r("01:00:10:00"), &EndRef::At(r("01:00:20:00")))
        );
        assert_eq!(
            (&a.clips()[1].start, &a.clips()[1].end),
            (&TimeRef::Frame(250), &EndRef::Duration(TimeRef::Frame(150)))
        );
        assert_eq!(a.clips()[2].end, EndRef::Duration(r("00:00:02:00")));
        assert_eq!(req.sources[1].start_timecode, Some(StartTimecode::Ignore));

        let again =
            parse(Path::new("/m/j.json"), &write(&req, &PartialOptions::default()), &Options::default())
                .unwrap();
        for (x, y) in req.sources.iter().zip(&again.sources) {
            assert_eq!(x.start_timecode, y.start_timecode);
            for (c, d) in x.clips().iter().zip(y.clips()) {
                assert_eq!((&c.start, &c.end, &c.name), (&d.start, &d.end, &d.name));
            }
        }

        let bad = r#"{"version":1,"videos":[{"input":"a.mov","start_timecode":"01:00","clips":[{"start":"1.5f","end":"end"}]}]}"#;
        let e = parse(Path::new("/m/j.json"), bad, &Options::default()).unwrap_err();
        let paths: Vec<_> = e.iter().map(|i| i.origin.to_string()).collect();
        assert!(paths.iter().any(|p| p.ends_with("videos[0].start_timecode")), "{paths:?}");
        assert!(paths.iter().any(|p| p.ends_with("videos[0].clips[0].start")), "{paths:?}");
    }

    /// T054: a video's `chapters` (all, or numbers and titles) and `cut_list` (path relative to
    /// the manifest, kind, EDL source), each instead of `clips`.
    #[test]
    fn chapters_and_cut_lists_instead_of_clips() {
        use crate::cutlist::CutListKind;
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("lists")).unwrap();
        std::fs::write(
            d.path().join("lists/cuts.edl"),
            "TITLE: t\nFCM: NON-DROP FRAME\n001  clip_A V C 00:00:01:00 00:00:02:00 01:00:00:00 01:00:01:00\n",
        )
        .unwrap();
        std::fs::write(d.path().join("lists/yt.txt"), "0:00 Intro\n0:30 Middle\n1:00 End\n").unwrap();
        std::fs::write(d.path().join("lists/plain.txt"), "0:01 0:02 one\n").unwrap();
        let text = r#"{"version":1,"videos":[
            {"input":"talk.mkv","chapters":"all"},
            {"input":"talk2.mkv","chapters":{"numbers":"2,4-6","titles":["Q&A"]}},
            {"input":"a.mov","cut_list":{"path":"lists/cuts.edl","kind":"edl","edl_source":"clip_A"},
             "start_timecode":"01:00:00:00","options":{"mode":"smart"}},
            {"input":"b.mp4","cut_list":{"path":"lists/yt.txt","kind":"youtube"}},
            {"input":"c.mp4","cut_list":{"path":"lists/plain.txt"}}]}"#;
        let m = d.path().join("m.json");
        let req = parse(&m, text, &Options::default()).unwrap();
        let select = |i: usize| match &req.sources[i].cuts {
            CutSource::Chapters { select } => select.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(select(0), crate::cutlist::chapters::ChapterSelect::all());
        assert_eq!(select(1).numbers, vec![2..=2, 4..=6]);
        assert_eq!(select(1).titles, ["Q&A"]);
        let CutSource::List(edl) = &req.sources[2].cuts else { panic!("{:?}", req.sources[2].cuts) };
        assert_eq!(edl.kind, CutListKind::Edl);
        assert_eq!(edl.file, d.path().join("lists/cuts.edl"), "relative to the manifest");
        assert_eq!(edl.edl_source.as_deref(), Some("clip_A"));
        assert_eq!(req.sources[2].overrides.mode, Some(crate::request::Mode::Smart));
        assert!(req.sources[2].start_timecode.is_some());
        let CutSource::List(yt) = &req.sources[3].cuts else { panic!() };
        assert_eq!(yt.kind, CutListKind::YouTube);
        // `auto` (the default): a plain clip list stays explicit clips.
        assert_eq!(req.sources[4].clips().len(), 1);

        // The writer keeps the declarative forms; reading it back gives the same sources.
        let out = write(&req, &PartialOptions::default());
        let again = parse(&m, &out, &Options::default()).unwrap();
        // Explicit clips from a clip list are written as clips: their origin becomes the manifest.
        let times = |s: &SourceRequest| {
            s.clips().iter().map(|c| (c.start.clone(), c.end.clone(), c.name.clone())).collect::<Vec<_>>()
        };
        for (a, b) in req.sources.iter().zip(&again.sources) {
            assert_eq!((&a.path, &a.start_timecode, times(a)), (&b.path, &b.start_timecode, times(b)));
            if !matches!(a.cuts, CutSource::Clips(_)) {
                assert_eq!(a.cuts, b.cuts);
            }
        }
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["videos"][0]["chapters"], "all");
        assert_eq!(v["videos"][1]["chapters"]["numbers"], "2,4-6");
        assert_eq!(v["videos"][2]["cut_list"]["kind"], "edl");
        assert!(v["videos"][0].get("clips").is_none(), "{out}");
    }

    /// T054: `clips`, `chapters` and `cut_list` exclude each other; bad values have their JSON
    /// path; errors inside the list file have the file's own line.
    #[test]
    fn cut_source_errors() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("bad.txt"), "0:00 Intro\n0:30 Middle\nnot a chapter\n").unwrap();
        let text = r#"{"version":1,"videos":[
            {"input":"a.mkv","chapters":"all","clips":[{"start":1,"end":2}]},
            {"input":"b.mkv","chapters":"all","cut_list":{"path":"x.edl"}},
            {"input":"c.mkv","chapters":"some"},
            {"input":"d.mkv","chapters":{"numbers":"0"}},
            {"input":"e.mkv","cut_list":{"path":"bad.txt","kind":"premiere"}},
            {"input":"f.mkv","cut_list":{"path":"bad.txt","kind":"clips","edl_source":"A"}},
            {"input":"g.mkv","cut_list":{"path":"bad.txt","kind":"youtube"}}]}"#;
        let m = d.path().join("m.json");
        let err = parse(&m, text, &Options::default()).unwrap_err();
        let where_: Vec<String> = err.iter().map(|i| i.origin.to_string()).collect();
        let has = |suffix: &str| where_.iter().any(|w| w.ends_with(suffix));
        assert!(has("m.json:videos[0]"), "{where_:?}");
        assert!(has("m.json:videos[1]"), "{where_:?}");
        assert!(has("m.json:videos[2].chapters"), "{where_:?}");
        assert!(has("m.json:videos[3].chapters.numbers"), "{where_:?}");
        assert!(has("m.json:videos[4].cut_list.kind"), "{where_:?}");
        assert!(has("m.json:videos[5].cut_list.edl_source"), "{where_:?}");
        assert!(has("bad.txt:3"), "an error inside the list has its own line: {where_:?}");
        let one = err.iter().find(|i| i.origin.to_string().ends_with("videos[0]")).unwrap();
        assert!(one.message.contains("only one of clips, chapters or cut_list"), "{}", one.message);
    }

    /// T054: a clip's informational `from` (and its transition) reads and writes unchanged.
    #[test]
    fn clips_keep_their_from() {
        let text = r#"{"version":1,"videos":[{"input":"a.mov","clips":[
            {"start":"0:01","end":"0:02","name":"clip_B",
             "from":{"kind":"edl_event","file":"/w/cuts.edl","line":6,"event":2,"reel":"TST","clip_name":"clip_B",
                     "transition":{"kind":"dissolve","frames":10}}},
            {"start":"0:03","end":"0:04","from":{"kind":"chapter","number":3,"title":"Setup"}},
            {"start":"0:05","end":"0:06","from":{"kind":"list_line","file":"/w/yt.txt","line":4,"list_kind":"youtube"}},
            {"start":"0:07","end":"0:08"}]}]}"#;
        let req = parse(Path::new("/m/j.json"), text, &Options::default()).unwrap();
        let c = req.sources[0].clips();
        let from = c[0].from.as_ref().unwrap();
        assert!(matches!(&from.origin, Origin::EdlEvent { event: 2, .. }), "{from:?}");
        assert_eq!(from.transition, Some(crate::cutlist::EntryNote::Dissolve { frames: 10 }));
        assert!(matches!(&c[1].from.as_ref().unwrap().origin, Origin::Chapter { number: 3, .. }));
        assert_eq!(c[3].from, None);
        // The clip's own origin is still where it sits in this manifest.
        assert!(matches!(&c[0].origin, Origin::JsonPath { path, .. } if path == "videos[0].clips[0]"));
        let again =
            parse(Path::new("/m/j.json"), &write(&req, &PartialOptions::default()), &Options::default())
                .unwrap();
        let froms =
            |r: &BatchRequest| r.sources[0].clips().iter().map(|c| c.from.clone()).collect::<Vec<_>>();
        assert_eq!(froms(&req), froms(&again));

        let bad = r#"{"version":1,"videos":[{"input":"a.mov","clips":[{"start":1,"end":2,"from":{"kind":"martian"}}]}]}"#;
        assert!(parse(Path::new("/m/j.json"), bad, &Options::default()).is_err());
    }
}
