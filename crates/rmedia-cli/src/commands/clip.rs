//! `rmedia clip` (US1): one clip per input from -s/-e/-d.

use std::path::{Path, PathBuf};

use rmedia_core::cutlist::chapters::ChapterSelect;
use rmedia_core::cutlist::{self, CutListKind};
use rmedia_core::doctor;
use rmedia_core::exec::{self, RunConfig};
use rmedia_core::plan::{self, Plan};
use rmedia_core::request::{
    AudioSel, BatchRequest, ClipRequest, CutSource, MULTI_SOURCE_NAME_TEMPLATE, Options, Origin,
    PartialOptions, SourceRequest, StreamSelection, SubSel,
};

use crate::render::{self, Output};
use crate::{Cli, ClipArgs, CommonArgs, ListKindArg, exit};

pub async fn run(cli: &Cli, args: &ClipArgs) -> u8 {
    let out = Output::new(args.common.json, cli.quiet, cli.verbose);
    if args.list_fit_targets {
        return list_fit_targets(&out);
    }

    // clap drops `requires = "list"` when an argument conflicting with --list (-s/-e/-d) is
    // given, so the rule is checked here too (contracts/cli.md: usage errors).
    if args.list.is_none() && (args.list_kind.is_some() || args.edl_source.is_some()) {
        eprintln!("error: --list-kind and --edl-source need --list");
        return exit::USAGE;
    }
    if args.edl_source.is_some()
        && !matches!(args.list_kind, None | Some(ListKindArg::Auto | ListKindArg::Edl))
    {
        eprintln!("error: --edl-source needs an EDL (--list-kind edl, or an .edl file)");
        return exit::USAGE;
    }

    // Parse clips first: input errors never need the engine.
    let by_chapters = args.chapters || args.chapters_select.is_some() || !args.chapters_title.is_empty();
    let cuts = if by_chapters {
        let numbers = match args.chapters_select.as_deref().map(ChapterSelect::parse_numbers) {
            None => Vec::new(),
            Some(Ok(n)) => n,
            Some(Err(msg)) => {
                eprintln!("error: --chapters-select: {msg}");
                return exit::USAGE;
            }
        };
        if args.chapters_title.iter().any(|t| t.trim().is_empty()) {
            eprintln!("error: --chapters-title needs a title");
            return exit::USAGE;
        }
        CutSource::Chapters { select: ChapterSelect { numbers, titles: args.chapters_title.clone() } }
    } else {
        match &args.list {
            Some(list) => {
                let kind = match args.list_kind {
                    None | Some(ListKindArg::Auto) => None,
                    Some(ListKindArg::Clips) => Some(CutListKind::Clips),
                    Some(ListKindArg::Edl) => Some(CutListKind::Edl),
                    Some(ListKindArg::Youtube) => Some(CutListKind::YouTube),
                    Some(ListKindArg::Losslesscut) => Some(CutListKind::LosslessCut),
                    Some(ListKindArg::LosslesscutFrames) => Some(CutListKind::LosslessCutFrames),
                };
                let cuts = match cutlist::load(&absolute(list), kind, args.edl_source.as_deref()) {
                    Ok(c) => c,
                    Err(issues) => return out.issues(&issues),
                };
                if args.edl_source.is_some()
                    && !matches!(&cuts, CutSource::List(l) if l.kind == CutListKind::Edl)
                {
                    eprintln!("error: --edl-source needs an EDL (--list-kind edl, or an .edl file)");
                    return exit::USAGE;
                }
                cuts
            }
            None => CutSource::Clips(match single_clip(args) {
                Ok(c) => vec![c],
                Err(msg) => return out.input_error(&msg),
            }),
        }
    };
    if !args.upscale && args.up.any() {
        let given = args.up.given();
        let verb = if given.len() == 1 { "needs" } else { "need" };
        eprintln!("error: {} {verb} --upscale", given.join(", "));
        return exit::USAGE;
    }
    if !args.gif && args.gifo.any() {
        let given = args.gifo.given();
        let verb = if given.len() == 1 { "needs" } else { "need" };
        eprintln!("error: {} {verb} --gif", given.join(", "));
        return exit::USAGE;
    }
    if let Some(msg) = args.gifo.usage_error().filter(|_| args.gif) {
        eprintln!("error: {msg}");
        return exit::USAGE;
    }
    if let Some(msg) = args.fit.usage_error(args.gif) {
        eprintln!("error: {msg}");
        return exit::USAGE;
    }
    if args.gifo.crop_path.is_some() {
        eprintln!("error: --crop-path is for `rmedia gif` (one video) or `rmedia upscale`");
        return exit::USAGE;
    }
    let opts = cli.locate();
    let (mut report, mut engine) = doctor::run(&opts, &rmedia_core::settings::Settings::load()).await;
    let Some(found) = engine.as_mut() else {
        return out.engine_error(&report.problems.join("; "));
    };
    if let Some(msg) = args.fit.options().and_then(|f| f.override_error(&found.1.video_targets)) {
        eprintln!("error: {msg}");
        return exit::USAGE;
    }
    let inputs = match super::scan::expand_inputs(
        &found.0,
        &args.inputs,
        args.inputs_from.as_deref(),
        &args.scan,
        args.common.output_dir.as_deref(),
        "clips",
        &out,
    )
    .await
    {
        Ok(i) => i,
        Err(code) => return code,
    };

    let mut defaults = options(&args.common, args.mode.into(), inputs.len() > 1);
    defaults.smart_fallback = !args.no_smart_fallback;
    if args.upscale {
        defaults.upscale = Some(args.up.options());
    }
    if args.gif {
        defaults.gif = Some(args.gifo.options());
    }
    defaults.fit = args.fit.options();
    let req = BatchRequest {
        defaults,
        sources: inputs
            .iter()
            .map(|p| SourceRequest {
                path: absolute(p),
                cuts: cuts.clone(),
                start_timecode: args.common.start_timecode.clone(),
                overrides: PartialOptions::default(),
                origin: Origin::Cli,
            })
            .collect(),
    };
    if let Err(code) = super::check_tiers(&mut report, found, &req).await {
        return code;
    }
    let (tools, caps) = engine.expect("checked above");

    let mut plan = plan::plan(&req, &tools, &caps, &super::interrupted()).await;
    if args.gif && args.common.dry_run && !args.gifo.no_sample && !plan.has_errors() {
        // As `rmedia gif`: the estimate runs short samples in a temporary folder (research R4).
        let ctrl_c = super::ctrl_c_token();
        if rmedia_core::gif::estimate::prepare(&mut plan, &tools, &ctrl_c.token).await.is_err() {
            return exit::CANCELLED;
        }
    }
    execute(plan, tools, args.common.dry_run, args.common.jobs, &out).await
}

/// Shared by clip/batch: report issues, dry-run, or run with live rendering and Ctrl-C.
pub async fn execute(
    plan: Plan,
    tools: rmedia_core::tools::Tools,
    dry_run: bool,
    jobs: Option<u16>,
    out: &Output,
) -> u8 {
    if plan.cancelled {
        return exit::CANCELLED;
    }
    if plan.has_errors() {
        out.plan_issues(&plan);
        return if plan.engine_errors_only() {
            exit::ENGINE
        } else if plan.no_chapters_only() {
            exit::NO_CHAPTERS
        } else {
            exit::INVALID_INPUT
        };
    }
    if dry_run {
        out.plan(&plan);
        return exit::OK;
    }
    out.plan_warnings(&plan);

    let temps: Vec<std::path::PathBuf> =
        plan.jobs.iter().flat_map(|j| std::iter::once(j.temp.clone()).chain(j.scratch.clone())).collect();
    let sink = render::sink(out, &plan);
    let cfg = RunConfig { jobs: jobs.map_or_else(exec::default_jobs, usize::from), ..RunConfig::default() };
    super::set_partials(temps);
    let handle = exec::start(plan, tools, cfg, sink.clone());
    let cancel = handle.cancel_token();
    let interrupt = super::interrupted();
    if interrupt.is_cancelled() {
        cancel.cancel(); // pressed after planning: every job is cancelled, and the summary says so
    }
    let ctrl_c = tokio::spawn(async move {
        interrupt.cancelled().await;
        cancel.cancel();
    });
    let summary = handle.wait().await;
    ctrl_c.abort();
    sink.finish();
    out.summary(&summary);
    u8::try_from(summary.exit_code).unwrap_or(exit::JOB_FAILED)
}

fn single_clip(args: &ClipArgs) -> Result<ClipRequest, String> {
    super::cli_range(args.start.as_deref(), args.end.as_deref(), args.duration.as_deref())
}

pub fn options(c: &CommonArgs, mode: rmedia_core::request::Mode, multi_source: bool) -> Options {
    let mut o = Options {
        mode,
        output_dir: c.output_dir.as_deref().map(absolute),
        container: c.container.clone(),
        on_exists: c.on_exists.into(),
        streams: StreamSelection {
            audio: if c.no_audio {
                AudioSel::None
            } else {
                c.audio.clone().map_or(AudioSel::All, AudioSel::Tracks)
            },
            subtitles: if c.no_subs { SubSel::None } else { SubSel::All },
        },
        ..Options::default()
    };
    if let Some(n) = &c.name {
        o.name_template = n.clone();
    } else if multi_source && c.output_dir.is_some() {
        // Many sources into one folder: one sub-folder per source.
        o.name_template = MULTI_SOURCE_NAME_TEMPLATE.to_owned();
    }
    o
}

pub fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// `--list-fit-targets [--json]`: the built-in and user video targets, plus any user target
/// files that could not be used (contracts/cli.md).
fn list_fit_targets(out: &Output) -> u8 {
    use rmedia_core::fit::target::VideoTargetRegistry;
    use rmedia_core::preset::PresetSource;
    use rmedia_core::upscale::estimate::human_bytes;
    use serde_json::json;
    let reg = VideoTargetRegistry::load(rmedia_core::settings::config_dir().as_deref());
    if out.json {
        let mut v = reg.listing();
        v["schema"] = json!(1);
        v["type"] = json!("fit_targets");
        render::print_json(&v);
    } else {
        for (t, src) in reg.list() {
            let secs = t.max_duration.round() as u64;
            let verified = if t.verified { "verified" } else { "unverified" };
            let source = match src {
                PresetSource::Builtin => "built-in".to_owned(),
                PresetSource::User(f) => format!("user ({})", f.display()),
            };
            println!(
                "{:<14} {:<20} {} · {:02}:{:02} · {} px · {verified}   {source}",
                t.id,
                render::clean(&t.name),
                human_bytes(t.max_bytes),
                secs / 60,
                secs % 60,
                t.long_side
            );
        }
        for p in reg.problems() {
            eprintln!(
                "warning: video target file {} ignored: {}",
                p.file.display(),
                render::clean(&p.message)
            );
        }
    }
    exit::OK
}
