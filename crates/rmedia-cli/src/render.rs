//! Output rendering: human (progress bars on stderr, results on stdout) or `--json`
//! (contracts/json-output.md). Every JSON document carries `"schema": 1`.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::{Arc, Mutex};

use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};
use rmedia_core::cutlist::{EntryNote, display_safe};
use rmedia_core::error::SkipCode;
use rmedia_core::event::{Event, EventSink, JobId, JobMeasure, JobOutcome, RunSummary};
use rmedia_core::pathser::lossy;
use rmedia_core::plan::ffargs::display_args;
use rmedia_core::plan::{Disposition, JobSpec, Plan, PlannedJob, Severity};
use rmedia_core::request::Origin;
use serde_json::{Value, json};

use crate::exit;

#[derive(Debug, Clone, Copy)]
pub struct Output {
    pub json: bool,
    pub quiet: bool,
    pub verbose: u8,
}

impl Output {
    pub fn new(json: bool, quiet: bool, verbose: u8) -> Self {
        Output { json, quiet, verbose }
    }

    pub fn input_error(&self, msg: &str) -> u8 {
        self.error_doc("INVALID_INPUT", msg);
        exit::INVALID_INPUT
    }

    pub fn engine_error(&self, msg: &str) -> u8 {
        self.error_doc("ENGINE_MISSING", msg);
        exit::ENGINE
    }

    fn error_doc(&self, code: &str, msg: &str) {
        if self.json {
            print_json(&json!({"schema": 1, "type": "error", "code": code, "message": msg}));
        }
        eprintln!("error: {msg}");
    }

    /// Input-file problems found before planning (exit 3).
    pub fn issues(&self, issues: &[rmedia_core::plan::Issue]) -> u8 {
        let plan = Plan {
            run_id: String::new(),
            jobs: Vec::new(),
            issues: issues.to_vec(),
            cancelled: false,
            smart: None,
            cut_lists: Vec::new(),
        };
        self.plan_issues(&plan);
        exit::INVALID_INPUT
    }

    pub fn plan_issues(&self, plan: &Plan) {
        if self.json {
            print_json(&plan_doc(plan));
        }
        for i in &plan.issues {
            let level = if i.severity == Severity::Error { "error" } else { "warning" };
            eprintln!("{level}: {i}");
        }
    }

    pub fn plan_warnings(&self, plan: &Plan) {
        if self.json || self.quiet {
            return;
        }
        for i in plan.issues.iter().filter(|i| i.severity == Severity::Warning) {
            eprintln!("warning: {}", i.message);
        }
        for j in &plan.jobs {
            for w in &j.warnings {
                eprintln!("warning: {}: {w}", file_name(&j.output));
            }
        }
    }

    /// Dry run: the plan, nothing written.
    pub fn plan(&self, plan: &Plan) {
        if self.json {
            print_json(&plan_doc(plan));
            return;
        }
        for j in &plan.jobs {
            let status = match &j.disposition {
                Disposition::Run => "would write".to_owned(),
                Disposition::Skip { reason } => format!("would skip ({reason})"),
            };
            println!("#{:<3} {status}: {}", j.id, j.output.display());
            let how = j.mode().map_or_else(|| j.kind().to_owned(), |m| format!("{m:?}").to_lowercase());
            let transition = match j.transition {
                Some(EntryNote::Dissolve { frames }) => format!("  dissolve {frames}"),
                Some(EntryNote::Wipe { frames }) => format!("  wipe {frames}"),
                None => String::new(),
            };
            println!(
                "     from {}  {} → {}  [{how}]{}{transition}",
                j.source.display(),
                j.requested.start,
                j.requested.end,
                cut_origin(&j.origin).map(|o| format!("  {o}")).unwrap_or_default()
            );
            if let Some(w) = &j.written {
                // The times as written, when timecode or frame numbers (contracts/cli.md).
                let side = |t: &Option<String>, f: Option<u64>| match (t, f) {
                    (Some(t), Some(f)) => format!("{t} (frame {f})"),
                    (Some(t), None) => t.clone(),
                    (None, _) => "-".to_owned(),
                };
                let f = j.frames.unwrap_or(rmedia_core::plan::FrameNumbers { start: None, end: None });
                println!("     as written: {} → {}", side(&w.start, f.start), side(&w.end, f.end));
            }
            if let Some(p) = j.predicted()
                && p.start != j.requested.start
            {
                println!(
                    "     fast mode starts at the keyframe at {} ({} early)",
                    p.start,
                    j.requested.start - p.start
                );
            }
            if let JobSpec::Upscale(u) = &j.spec {
                let up = &u.up;
                println!(
                    "     preset {} {}x{}, reframe {}, tier {} ({})",
                    up.preset.id,
                    up.target.0,
                    up.target.1,
                    format!("{:?}", up.reframe).to_lowercase(),
                    format!("{:?}", up.tier.tier).to_lowercase(),
                    up.tier.reason
                );
                if up.tier.suggest.is_some() {
                    println!(
                        "     suggestion: --tier ai may recover more detail from this low-resolution source"
                    );
                }
                println!("     {}", reframe_line(&up.reframe_applied, &up.analysis));
                println!(
                    "     estimate ~{}, ~{:.0} s",
                    rmedia_core::upscale::estimate::human_bytes(up.estimate.bytes),
                    up.estimate.secs.max(1.0)
                );
            }
            if let JobSpec::Gif(g) = &j.spec {
                gif_lines(&g.gif);
            }
            if let Some(f) = job_fit(&j.spec) {
                println!("     {}", fit_line(f));
            }
            if let Some(s) = &j.smart {
                println!("     {}", smart_line(s));
            }
            // A smart fallback is shown by the line above.
            let fallback = |w: &String| {
                j.notices
                    .iter()
                    .any(|n| n.code == rmedia_core::error::IssueCode::SmartFallback && &n.message == w)
            };
            for w in j.warnings.iter().filter(|w| !fallback(w)) {
                println!("     warning: {w}");
            }
            if self.verbose > 0 {
                for c in j.commands() {
                    println!("     {} {}", program_name(c.program), shell_words(&display_args(&c.args)));
                }
            }
        }
        for c in &plan.cut_lists {
            let s = if c.clips == 1 { "" } else { "s" };
            let mut from = c.file.as_deref().map_or_else(|| c.kind.clone(), file_name);
            if let Some(fcm) = c.fcm {
                from.push_str(match fcm {
                    rmedia_core::cutlist::Fcm::Drop => ", FCM DROP FRAME",
                    rmedia_core::cutlist::Fcm::NonDrop => ", FCM NON-DROP FRAME",
                });
            }
            if let Some(tc) = &c.start_timecode {
                from.push_str(&format!(", start timecode {tc}"));
            }
            println!("plan: {} clip{s} from {} ({from})", c.clips, file_name(&c.source));
            // Unselected chapters are listed only with --verbose (contracts: data-model.md › SkipCode).
            for k in c.skipped.iter().filter(|k| self.verbose > 0 || k.code != SkipCode::NotSelected) {
                println!("skipped: {}: {} ({})", k.origin, k.code, display_safe(&k.message));
            }
            for n in &c.notes {
                println!("note: {}", display_safe(n));
            }
        }
        for i in plan.issues.iter().filter(|i| i.severity == Severity::Warning) {
            // Where it is, when that's a file (a list's line, a manifest's path).
            match &i.origin {
                Origin::Cli | Origin::Gui => println!("warning: {}", display_safe(&i.message)),
                o => println!("warning: {}: {}", display_safe(&o.to_string()), display_safe(&i.message)),
            }
        }
        // "The MP4 would be smaller", once per run (US3 scenario 2).
        let hint = plan.jobs.iter().find_map(|j| match &j.spec {
            JobSpec::Gif(g) => g.gif.estimate.mp4_bytes.map(|m| (g.gif.estimate.bytes, m)),
            _ => None,
        });
        if let Some((gif, mp4)) = hint {
            mp4_note(gif, mp4);
        }
        if let Some(t) = &plan.smart
            && plan.jobs.len() > 1
        {
            println!("{}", smart_totals_line(t));
        }
        let skipped = plan.jobs.iter().filter(|j| j.disposition != Disposition::Run).count();
        let noun = if plan.jobs.iter().all(|j| j.kind() == "clip") { "clip(s)" } else { "job(s)" };
        println!(
            "{} {noun} planned, {skipped} would be skipped. Nothing was written (dry run).",
            plan.jobs.len() - skipped
        );
    }

    pub fn summary(&self, s: &RunSummary) {
        if self.json {
            return; // the summary line was streamed by the sink
        }
        for j in &s.jobs {
            match &j.outcome {
                JobOutcome::Succeeded {
                    output,
                    measure: JobMeasure::Clip { actual, adjusted, smart, fit },
                } => {
                    let mut note = if *adjusted {
                        format!(
                            "  (actual {} → {}, requested {} → {})",
                            actual.start, actual.end, j.requested.start, j.requested.end
                        )
                    } else {
                        String::new()
                    };
                    // Feature 004: what smart mode did (contracts/cli.md).
                    match smart {
                        Some(s) if s.fallback.is_none() => {
                            note.push_str(&format!("  (smart, {:.0}% copied)", s.copied_share * 100.0));
                        }
                        Some(s) => {
                            let reason = s.fallback.map(|r| r.as_str()).unwrap_or_default();
                            note.push_str(&format!("  (accurate (smart fallback: {reason}))"));
                        }
                        None => {}
                    }
                    if let Some(f) = fit {
                        note.push_str(&format!("  {}", fit_note(f)));
                    }
                    println!("✓ {}{note}", output.display());
                }
                JobOutcome::Succeeded { output, measure: JobMeasure::Upscale { fit, .. } } => {
                    let note = fit.as_ref().map(|f| format!("  {}", fit_note(f))).unwrap_or_default();
                    println!("✓ {}{note}", output.display());
                }
                JobOutcome::Succeeded {
                    output,
                    measure:
                        JobMeasure::Gif {
                            bytes,
                            width,
                            height,
                            fps,
                            colours,
                            dither,
                            engine,
                            search,
                            trimmed,
                            ..
                        },
                } => {
                    let palette = match (colours, dither) {
                        (Some(c), Some(d)) => format!(", {c} colours, dither {}", d.label()),
                        _ => String::new(),
                    };
                    println!(
                        "✓ {}  ({}, {width}x{height}, {fps:.3} fps{palette}, {})",
                        output.display(),
                        rmedia_core::upscale::estimate::human_bytes(*bytes),
                        format!("{engine:?}").to_lowercase()
                    );
                    if let Some(r) = search {
                        let lowered = lowered_text(&r.lowered);
                        println!("  budget search: {} encodes{lowered}", r.encodes);
                    }
                    if let Some(t) = trimmed {
                        println!("  trimmed to {} → {} to fit the budget", t.start, t.end);
                    }
                }
                JobOutcome::Skipped { reason } => println!("- {} skipped: {reason}", j.output.display()),
                JobOutcome::Failed { error } => {
                    println!("✗ {} failed: {}", j.output.display(), error.message);
                    if self.verbose > 0
                        && let Some(tail) = &error.stderr_tail
                    {
                        eprintln!("{tail}");
                    }
                }
                JobOutcome::Cancelled => println!("✗ {} cancelled", j.output.display()),
            }
        }
        let hint = s.jobs.iter().find_map(|j| match &j.outcome {
            JobOutcome::Succeeded {
                measure: JobMeasure::Gif { bytes, mp4_estimate: Some(m), .. }, ..
            } => Some((Some(*bytes), *m)),
            _ => None,
        });
        if let Some((gif, mp4)) = hint {
            mp4_note(gif, mp4);
        }
        println!(
            "{} succeeded, {} skipped, {} failed, {} cancelled",
            s.succeeded, s.skipped, s.failed, s.cancelled
        );
    }
}

/// "As a Reddit MP4 this would be about …": printed once per run when it is smaller.
fn mp4_note(gif: Option<u64>, mp4: u64) {
    use rmedia_core::upscale::estimate::human_bytes;
    if gif.is_none_or(|g| mp4 < g) {
        println!(
            "note: as a Reddit MP4 (--format mp4, silent loop) this would be about {}; Reddit converts GIFs to video anyway",
            human_bytes(mp4)
        );
    }
}

/// The GIF part of a dry-run job (contracts/cli.md › Human dry run).
fn gif_lines(g: &rmedia_core::gif::GifPlan) {
    use rmedia_core::gif::plan::EstimateFrom;
    use rmedia_core::upscale::estimate::human_bytes;
    let t = &g.target;
    let unverified = if t.verified { "" } else { ", limits unverified" };
    println!(
        "     target {} ({}{unverified}), {}, engine {} ({})",
        t.id,
        clean(&t.name),
        g.format.ext(),
        format!("{:?}", g.engine).to_lowercase(),
        g.engine_reason
    );
    let s = &g.start;
    if g.format == rmedia_core::gif::Format::Mp4 {
        let fps = rmedia_core::gif::timing::fps_text(g.mp4_rate);
        println!("     {}x{}, {fps} fps, H.264, silent loop", s.width, s.height);
    } else {
        let timing = s.timing();
        let fps = rmedia_core::gif::timing::fps_text(s.rate);
        let fps = if timing.exact {
            format!("{fps} fps")
        } else {
            format!("{fps} fps (≈ {:.2} cs, approximate)", timing.avg_cs)
        };
        let palette = if s.gifski.is_some() {
            String::new()
        } else {
            format!(", {} colours, dither {}", s.colours, s.dither.label())
        };
        println!("     {}x{}, {fps}{palette}", s.width, s.height);
    }
    if let Some(b) = g.budget {
        println!("     budget {} soft / {} hard", human_bytes(b.soft), human_bytes(b.hard));
    }
    match (g.estimate.bytes, g.estimate.from) {
        (Some(bytes), from) => {
            let how = if from == EstimateFrom::Search { "after the budget search" } else { "from a sample" };
            println!("     estimate ~{} ({how}){}", human_bytes(bytes), lowered_text(&g.estimate.lowered));
        }
        (None, _) => println!("     estimate pending (not sampled)"),
    }
}

/// `; lowered lossy 10 → 70, width 720 → 584` (FR-012), or nothing.
fn lowered_text(lowered: &[rmedia_core::gif::plan::Lowered]) -> String {
    let show = |v: &serde_json::Value| match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Object(o) => o
            .iter()
            .map(
                |(k, v)| {
                    if k == "type" { v.as_str().unwrap_or_default().to_owned() } else { format!("{k} {v}") }
                },
            )
            .collect::<Vec<_>>()
            .join(" "),
        other => other.to_string(),
    };
    if lowered.is_empty() {
        return String::new();
    }
    let parts: Vec<String> =
        lowered.iter().map(|l| format!("{} {} → {}", l.setting, show(&l.from), show(&l.to))).collect();
    format!("; lowered {}", parts.join(", "))
}

fn program_name(p: rmedia_core::plan::Program) -> &'static str {
    use rmedia_core::plan::Program;
    match p {
        Program::Ffmpeg => "ffmpeg",
        Program::AiWorker => "rmedia-sr",
        Program::Gifsicle => "gifsicle",
        Program::Gifski => "gifski",
    }
}

/// Replaces control characters (incl. ANSI escapes) in untrusted text before printing it.
pub fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn shell_words(args: &[String]) -> String {
    args.iter()
        .map(
            |a| {
                if a.contains([' ', '"', '\'']) {
                    format!("\"{}\"", a.replace('"', "\\\""))
                } else {
                    a.clone()
                }
            },
        )
        .collect::<Vec<_>>()
        .join(" ")
}

/// Set once the run's `summary` line is streamed.
static SUMMARY_SENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The `summary` line of a run cancelled before it started (Ctrl-C while scanning, checking the
/// GPU or planning): no jobs, exit 130. Nothing when the run already streamed its own.
pub fn cancelled_summary() {
    if !SUMMARY_SENT.load(std::sync::atomic::Ordering::Relaxed) {
        let s = RunSummary { exit_code: i32::from(crate::exit::CANCELLED), ..Default::default() };
        let mut v = serde_json::to_value(&s).expect("summary json");
        v["type"] = json!("summary");
        v["schema"] = json!(1);
        print_json(&v);
    }
}

pub fn print_json(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = serde_json::to_writer(&mut out, v);
    let _ = writeln!(out);
}

fn origin_fields(o: &Origin, v: &mut serde_json::Map<String, Value>) {
    match o {
        Origin::Line { file, line } => {
            v.insert("file".into(), json!(lossy(file)));
            v.insert("line".into(), json!(line));
        }
        Origin::JsonPath { file, path } => {
            v.insert("file".into(), json!(lossy(file)));
            v.insert("json_path".into(), json!(path));
        }
        Origin::Chapter { number, title } => {
            v.insert("chapter".into(), json!(number));
            if let Some(t) = title {
                v.insert("title".into(), json!(display_safe(t)));
            }
        }
        Origin::EdlEvent { file, line, event, reel, clip_name } => {
            v.insert("file".into(), json!(lossy(file)));
            v.insert("line".into(), json!(line));
            v.insert("event".into(), json!(event));
            v.insert("reel".into(), json!(reel));
            if let Some(n) = clip_name {
                v.insert("clip_name".into(), json!(n));
            }
        }
        Origin::ListLine { file, line, list_kind } => {
            v.insert("file".into(), json!(lossy(file)));
            v.insert("line".into(), json!(line));
            v.insert("list_kind".into(), json!(list_kind));
        }
        Origin::Cli | Origin::Gui => {}
    }
}

fn job_doc(j: &PlannedJob) -> Value {
    let mut v = json!({
        "id": j.id,
        "source": lossy(&j.source),
        "output": lossy(&j.output),
        "requested": j.requested,
        "origin": j.origin,
        "warnings": j.warnings,
        "argv": display_args(&j.args()),
    });
    let m = v.as_object_mut().expect("object");
    if let Some(mode) = j.mode() {
        m.insert("mode".into(), json!(mode));
    }
    match &j.disposition {
        Disposition::Run => m.insert("status".into(), json!("planned")),
        Disposition::Skip { reason } => {
            m.insert("skip_reason".into(), json!(reason));
            m.insert("status".into(), json!("skip"))
        }
    };
    if let Some(p) = j.predicted() {
        m.insert("predicted".into(), json!(p));
    }
    if let Some(w) = &j.written {
        m.insert("written".into(), json!(w));
    }
    if let Some(f) = &j.frames {
        m.insert("frames".into(), json!(f));
    }
    if let Some(t) = &j.transition {
        m.insert("transition".into(), json!(t));
    }
    if !j.notices.is_empty() {
        m.insert("notices".into(), json!(j.notices));
    }
    if let Some(s) = &j.smart {
        m.insert("smart".into(), json!(s));
        if s.copy.is_some() {
            let pipeline: Vec<Value> = j.commands().iter().map(|c| json!(display_args(&c.args))).collect();
            m.insert("pipeline".into(), json!(pipeline));
            // The join reads its list of parts relative to the scratch folder.
            if let Some(cwd) = &j.scratch {
                m.insert("cwd".into(), json!(lossy(cwd)));
            }
        }
    }
    if let JobSpec::Upscale(u) = &j.spec {
        m.insert("kind".into(), json!("upscale"));
        m.insert("upscale".into(), u.up.to_json());
        if let Some(p) = j.pipeline() {
            m.insert(
                "pipeline".into(),
                json!([display_args(&p.decode), display_args(&p.worker), display_args(&p.encode)]),
            );
        }
        if let Some(cwd) = &j.scratch {
            m.insert("cwd".into(), json!(lossy(cwd)));
        }
    }
    if let Some(f) = &j.fit {
        m.insert("fit".into(), json!(f));
        // Every pass, in order (`argv` is the one that writes the output), run in the scratch
        // folder that holds the pass log.
        let pipeline: Vec<Value> = j.commands().iter().map(|c| json!(display_args(&c.args))).collect();
        m.insert("pipeline".into(), json!(pipeline));
        if let Some(cwd) = &j.scratch {
            m.insert("cwd".into(), json!(lossy(cwd)));
        }
    }
    if let JobSpec::Gif(g) = &j.spec {
        m.insert("kind".into(), json!("gif"));
        m.insert("gif".into(), g.gif.to_json());
        let pipeline: Vec<Value> = j.commands().iter().map(|c| json!(display_args(&c.args))).collect();
        m.insert("pipeline".into(), json!(pipeline));
    }
    v
}

/// A clip's or an upscale's fit (feature 005).
fn job_fit(spec: &JobSpec) -> Option<&rmedia_core::fit::plan::FitPlan> {
    match spec {
        JobSpec::Clip(c) => c.fit.as_ref(),
        JobSpec::Upscale(u) => u.cut.fit.as_ref(),
        JobSpec::Gif(_) => None,
    }
}

/// The dry run's fit line (contracts/cli.md › Dry run), e.g.
/// `fit reddit-video (unverified): 1920x1080 30 fps · video 4,227 kb/s + audio 128 kb/s (budget) · 98.0 MB of 100 MB`.
pub(crate) fn fit_line(f: &rmedia_core::fit::plan::FitPlan) -> String {
    use rmedia_core::fit::plan::Mode;
    use rmedia_core::upscale::estimate::human_bytes;
    let verified = if f.target.verified { "" } else { " (unverified)" };
    let fps = f.fps_f64();
    let fps = if (fps - fps.round()).abs() < 1e-6 { format!("{fps:.0}") } else { format!("{fps:.2}") };
    let (w, h) = f.size;
    let body = match f.mode {
        Mode::Budget => {
            let audio = f
                .audio_kbps
                .map_or_else(|| ", no audio".to_owned(), |a| format!(" + audio {} kb/s", thousands(a)));
            format!(
                "{w}x{h} {fps} fps · video {} kb/s{audio} (budget) · {} of {}",
                thousands(f.video_kbps),
                human_bytes(f.predicted_bytes),
                human_bytes(f.cap)
            )
        }
        Mode::Quality => {
            let audio =
                f.audio_kbps.map_or_else(|| ", no audio".to_owned(), |a| format!(" + {} kb/s", thousands(a)));
            format!(
                "{w}x{h} {fps} fps quality · crf {} ≤ {} kb/s{audio} · ≤ {} of {} (a {:.0} s range)",
                f.crf.unwrap_or(f.target.quality.crf),
                thousands(f.video_kbps),
                human_bytes(f.predicted_bytes),
                human_bytes(f.cap),
                f.len
            )
        }
    };
    format!("fit {}{verified}: {body}", f.target.id)
}

/// `4227` → `4,227`.
fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `smart: head 0.680 s (17 fr) re-encoded · copy 16.000 s (400 fr) · … · 92% copied`, or
/// `smart → accurate: <reason>` (contracts/cli.md).
fn smart_line(s: &rmedia_core::plan::SmartSummary) -> String {
    let Some(copy) = s.copy else {
        let why = s.fallback.map_or("the keyframes could not be read", |r| r.message());
        return format!("smart → accurate: {why}");
    };
    let part = |p: rmedia_core::smart::Part| {
        format!("{:.3} s ({} fr)", (p.span.end - p.span.start).as_secs_f64(), p.frames)
    };
    let mut parts = Vec::new();
    if let Some(h) = s.head {
        parts.push(format!("head {} re-encoded", part(h)));
    }
    parts.push(format!("copy {}", part(copy)));
    if let Some(t) = s.tail {
        parts.push(format!("tail {} re-encoded", part(t)));
    }
    parts.push(format!("{:.0}% copied", s.copied_share.unwrap_or(0.0) * 100.0));
    format!("smart: {}", parts.join(" · "))
}

/// `smart: 3 jobs; fallback: 2 (open_gop 1, vfr 1)` (contracts/cli.md).
fn smart_totals_line(t: &rmedia_core::plan::SmartTotals) -> String {
    let fallback = t.fallback.values().sum::<usize>() + t.unreadable;
    let mut reasons: Vec<String> = t.fallback.iter().map(|(r, n)| format!("{r} {n}")).collect();
    if t.unreadable > 0 {
        reasons.push(format!("keyframes unreadable {}", t.unreadable));
    }
    reasons.sort();
    let mut line = format!("smart: {} jobs; fallback: {fallback}", t.smart);
    if !reasons.is_empty() {
        line.push_str(&format!(" ({})", reasons.join(", ")));
    }
    if t.not_applied > 0 {
        line.push_str(&format!("; not applied: {}", t.not_applied));
    }
    line
}

/// `reframe: smart, 2 shots; fallback 00:40–00:44` (contracts/cli.md › Human dry run).
fn reframe_line(
    applied: &rmedia_core::upscale::Reframe,
    analysis: &rmedia_core::upscale::AnalysisState,
) -> String {
    use rmedia_core::upscale::AnalysisState;
    let name = format!("{applied:?}").to_lowercase();
    match analysis {
        AnalysisState::NotNeeded => format!("reframe: {name}"),
        AnalysisState::Pending => format!("reframe: {name} (analysis pending)"),
        AnalysisState::Ready(a, _) => {
            let ranges: Vec<String> = a.fallback_ranges.iter().map(|r| span_label(r.start, r.end)).collect();
            let fallback = if ranges.is_empty() {
                String::new()
            } else {
                format!("; blurred background {}", ranges.join(", "))
            };
            format!("reframe: {name}, {} shot(s){fallback}", a.shots.len())
        }
    }
}

/// `00:55–00:58`, or `00:55.2–00:55.8` for a range shorter than a second or one that whole
/// seconds would show as zero length.
fn span_label(start: rmedia_core::Ts, end: rmedia_core::Ts) -> String {
    let mmss = |t: rmedia_core::Ts| {
        let s = t.as_secs_f64().round() as u64;
        format!("{:02}:{:02}", s / 60, s % 60)
    };
    let (a, b) = (mmss(start), mmss(end));
    if a != b && end.as_secs_f64() - start.as_secs_f64() >= 1.0 {
        return format!("{a}–{b}");
    }
    let tenths = |t: rmedia_core::Ts| {
        let d = (t.as_secs_f64() * 10.0).round() as u64;
        format!("{:02}:{:02}.{}", d / 600, d / 10 % 60, d % 10)
    };
    format!("{}–{}", tenths(start), tenths(end))
}

fn plan_doc(plan: &Plan) -> Value {
    let issues: Vec<Value> = plan
        .issues
        .iter()
        .map(|i| {
            let mut m = serde_json::Map::new();
            m.insert("severity".into(), json!(i.severity));
            m.insert("code".into(), json!(i.code));
            origin_fields(&i.origin, &mut m);
            m.insert("message".into(), json!(i.message));
            if let Some(d) = &i.detail {
                // A fit's refusal carries its own detail (`min_cap`, feature 005).
                m.insert("detail".into(), json!(d));
            } else if i.code == rmedia_core::error::IssueCode::BudgetUnreachable {
                // A GIF's: at plan time only the static floor is checked (contracts/json-output.md).
                m.insert("detail".into(), json!({"min_bytes": rmedia_core::gif::plan::MIN_BUDGET}));
            }
            Value::Object(m)
        })
        .collect();
    let skipped = plan.jobs.iter().filter(|j| j.disposition != Disposition::Run).count();
    let errors = plan.issues.iter().filter(|i| i.severity == Severity::Error).count();
    let mut doc = json!({
        "schema": 1,
        "type": "plan",
        "run_id": plan.run_id,
        "jobs": plan.jobs.iter().map(job_doc).collect::<Vec<_>>(),
        "issues": issues,
        "summary": {"planned": plan.jobs.len() - skipped, "skipped": skipped, "errors": errors},
    });
    if let Some(t) = &plan.smart {
        doc["smart"] = json!(t);
    }
    if !plan.cut_lists.is_empty() {
        doc["cut_lists"] = json!(plan.cut_lists);
    }
    doc
}

/// A job's origin when it came from chapters or a cut list (shown in the dry run).
fn cut_origin(o: &Origin) -> Option<String> {
    match o {
        Origin::Chapter { .. } | Origin::EdlEvent { .. } | Origin::ListLine { .. } => Some(o.to_string()),
        _ => None,
    }
}

/// A fit job's result (feature 005, contracts/cli.md): its size against the cap, the size and
/// how it was encoded.
pub fn fit_note(f: &rmedia_core::fit::FitOutcome) -> String {
    use rmedia_core::fit::plan::Mode;
    let human = rmedia_core::upscale::estimate::human_bytes;
    let share = (f.bytes as f64 / f.cap as f64 * 100.0).floor();
    let passes = match (f.mode, f.attempts.len()) {
        (Mode::Quality, 1) => "1 pass".to_owned(),
        (Mode::Quality, n) => format!("1 pass, then 2 passes ({} retries)", n - 1),
        (Mode::Budget, 1) => "2 passes".to_owned(),
        (Mode::Budget, 2) => "2 passes, 1 retry".to_owned(),
        (Mode::Budget, n) => format!("2 passes, {} retries", n - 1),
    };
    let trimmed = if f.trimmed { " · trimmed" } else { "" };
    format!(
        "{} of {} ({share:.0}%) · {}x{}{trimmed} · {passes}",
        human(f.bytes),
        human(f.cap),
        f.size.0,
        f.size.1
    )
}

/// Event sink for a run.
pub enum RenderSink {
    Json,
    Human {
        multi: MultiProgress,
        labels: HashMap<JobId, String>,
        bars: Mutex<HashMap<JobId, ProgressBar>>,
        /// The job warnings `plan_warnings` printed before the run. The executor sends them
        /// again as events (for the JSON stream and the desktop), so they are not shown twice.
        planned: HashSet<(JobId, String)>,
    },
}

impl std::fmt::Debug for RenderSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RenderSink::Json => "RenderSink::Json",
            RenderSink::Human { .. } => "RenderSink::Human",
        })
    }
}

pub fn sink(out: &Output, plan: &Plan) -> Arc<RenderSink> {
    if out.json {
        return Arc::new(RenderSink::Json);
    }
    let target = if out.quiet { ProgressDrawTarget::hidden() } else { ProgressDrawTarget::stderr() };
    let multi = MultiProgress::with_draw_target(target);
    crate::logging::set_progress(&multi);
    Arc::new(RenderSink::Human {
        multi,
        labels: plan.jobs.iter().map(|j| (j.id, file_name(&j.output))).collect(),
        bars: Mutex::new(HashMap::new()),
        planned: plan.jobs.iter().flat_map(|j| j.warnings.iter().map(|w| (j.id, w.clone()))).collect(),
    })
}

impl RenderSink {
    /// Whether a warning event still needs printing: one raised during the run, not a planned one.
    fn is_new_warning(&self, job_id: JobId, message: &str) -> bool {
        match self {
            RenderSink::Json => true,
            RenderSink::Human { planned, .. } => !planned.contains(&(job_id, message.to_owned())),
        }
    }

    pub fn finish(&self) {
        if let RenderSink::Human { multi, .. } = self {
            let _ = multi.clear();
        }
    }
}

impl EventSink for RenderSink {
    fn emit(&self, event: Event) {
        match self {
            RenderSink::Json => {
                let mut v = match &event {
                    Event::RunFinished { summary } => {
                        SUMMARY_SENT.store(true, std::sync::atomic::Ordering::Relaxed);
                        let mut v = serde_json::to_value(summary).expect("summary json");
                        v["type"] = json!("summary");
                        v
                    }
                    e => serde_json::to_value(e).expect("event json"),
                };
                v["schema"] = json!(1);
                print_json(&v);
            }
            RenderSink::Human { multi, labels, bars, .. } => {
                // A panic elsewhere while the lock was held leaves only bars behind; keep going.
                let mut bars = bars.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                match event {
                    Event::JobStarted { job_id } => {
                        let pb = multi.add(ProgressBar::new(1000));
                        pb.set_style(
                            ProgressStyle::with_template("{prefix} [{bar:28}] {percent:>3}% {msg}")
                                .expect("template")
                                .progress_chars("=> "),
                        );
                        pb.set_prefix(labels.get(&job_id).cloned().unwrap_or_default());
                        bars.insert(job_id, pb);
                    }
                    Event::JobProgress { job_id, fraction, eta_ms, speed, .. } => {
                        if let Some(pb) = bars.get(&job_id) {
                            pb.set_position((fraction * 1000.0) as u64);
                            let mut msg = String::new();
                            if let Some(s) = speed {
                                msg.push_str(&format!("{s:.1}x "));
                            }
                            if let Some(ms) = eta_ms {
                                msg.push_str(&format!("{}s left", ms.div_ceil(1000)));
                            }
                            pb.set_message(msg);
                        }
                    }
                    Event::JobWarning { job_id, message, .. } if self.is_new_warning(job_id, &message) => {
                        let label = labels.get(&job_id).cloned().unwrap_or_default();
                        let _ = multi.println(format!("warning: {label}: {message}"));
                    }
                    Event::JobFinished { job_id, outcome } => {
                        if let Some(pb) = bars.remove(&job_id) {
                            let msg = match outcome {
                                JobOutcome::Succeeded { .. } => "done",
                                JobOutcome::Skipped { .. } => "skipped",
                                JobOutcome::Failed { .. } => "failed",
                                JobOutcome::Cancelled => "cancelled",
                            };
                            pb.finish_with_message(msg);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmedia_core::Ts;

    fn human(planned: &[(JobId, &str)]) -> RenderSink {
        RenderSink::Human {
            multi: MultiProgress::with_draw_target(ProgressDrawTarget::hidden()),
            labels: HashMap::new(),
            bars: Mutex::new(HashMap::new()),
            planned: planned.iter().map(|&(id, w)| (id, w.to_owned())).collect(),
        }
    }

    #[test]
    fn a_planned_warning_is_not_printed_again_during_the_run() {
        let sink = human(&[(1, "15 fps is shown as 6–7 cs frame delays (≈ 15.0 fps)")]);
        assert!(!sink.is_new_warning(1, "15 fps is shown as 6–7 cs frame delays (≈ 15.0 fps)"));
    }

    #[test]
    fn a_range_shorter_than_a_second_is_not_shown_as_zero_length() {
        let s = |a: f64, b: f64| span_label(Ts::from_secs_f64(a), Ts::from_secs_f64(b));
        assert_eq!(s(55.2, 55.8), "00:55.2–00:55.8");
        assert_eq!(s(54.6, 55.4), "00:54.6–00:55.4");
        assert_eq!(s(59.9, 60.4), "00:59.9–01:00.4");
        // A second or more keeps the short form.
        assert_eq!(s(55.0, 58.0), "00:55–00:58");
        assert_eq!(s(54.6, 55.6), "00:55–00:56");
        assert_eq!(s(59.0, 86.4), "00:59–01:26");
    }

    #[test]
    fn a_poisoned_bar_lock_does_not_stop_progress_output() {
        let sink = human(&[]);
        let RenderSink::Human { bars, .. } = &sink else { unreachable!() };
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = bars.lock().unwrap();
            panic!("poison the lock");
        }));
        assert!(bars.is_poisoned());
        sink.emit(Event::JobStarted { job_id: 1 });
        let RenderSink::Human { bars, .. } = &sink else { unreachable!() };
        assert!(bars.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains_key(&1));
    }

    #[test]
    fn a_warning_raised_during_the_run_is_printed() {
        let sink = human(&[(1, "15 fps is shown as 6–7 cs frame delays (≈ 15.0 fps)")]);
        assert!(sink.is_new_warning(1, "gifski is not available; using the built-in engine"));
        // The same text on another job was not printed for that job.
        assert!(sink.is_new_warning(2, "15 fps is shown as 6–7 cs frame delays (≈ 15.0 fps)"));
    }
}
