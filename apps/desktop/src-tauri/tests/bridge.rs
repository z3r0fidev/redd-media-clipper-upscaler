//! T057: the desktop operations without a webview, including CLI↔GUI parity (SC-008).

// `std::env::set_var` is unsafe in edition 2024; it is called once before any reader (see `state`).
#![allow(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use rmedia_core::event::{Event, EventSink, JobOutcome};
use rmedia_core::settings::Settings;
use rmedia_core::upscale::{Reframe, TierChoice, UpscaleOptions};
use rmedia_desktop::ops::{AnalysisEvent, AppState, RangeArg};
use rmedia_testkit::{Fixture, fixture, require_ffmpeg, sha256};
use serde_json::json;

#[derive(Default)]
struct Collect(Mutex<Vec<Event>>);
impl EventSink for Collect {
    fn emit(&self, e: Event) {
        self.0.lock().unwrap().push(e);
    }
}

fn cli_bin() -> PathBuf {
    std::env::var_os("RMEDIA_CLI_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/debug/rmedia"))
}

async fn state(dir: &Path) -> AppState {
    // Never touch the developer's real settings file.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let cfg = std::env::temp_dir().join(format!("rmedia-test-config-{}", std::process::id()));
        let cache = std::env::temp_dir().join(format!("rmedia-test-cache-{}", std::process::id()));
        // SAFETY: set once, before any test thread reads the variables.
        unsafe {
            std::env::set_var("RMEDIA_CONFIG_DIR", cfg);
            std::env::set_var("RMEDIA_CACHE_DIR", cache);
        }
    });
    AppState::new(Settings::default(), dir.join("cache")).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn only_user_chosen_paths_are_usable() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mp4");
    std::fs::copy(fixture(Fixture::Gop50Mp4), &src).unwrap();
    let st = state(d.path()).await;
    assert!(st.probe(&src).await.unwrap_err().contains("was not opened"));
    let manifest = json!({"version":1,"videos":[{"input": src, "clips":[{"start":1,"end":2}]}]});
    assert!(st.plan(&manifest).await.is_err());
    assert!(st.export_manifest(&manifest, &d.path().join("q.json")).unwrap_err().contains("Save dialog"));
    st.allow(std::slice::from_ref(&src));
    assert!(st.probe(&src).await.is_ok());
    // A picked folder allows what is inside it, but not its siblings.
    let other = tempfile::tempdir().unwrap();
    std::fs::copy(fixture(Fixture::Gop50Mp4), other.path().join("b.mp4")).unwrap();
    st.allow(&[d.path().to_path_buf()]);
    assert!(st.probe(&src).await.is_ok());
    assert!(st.probe(&other.path().join("b.mp4")).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn preview_direct_or_proxy() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let mp4 = d.path().join("a.mp4");
    let mkv = d.path().join("b.mkv");
    std::fs::copy(fixture(Fixture::Gop50Mp4), &mp4).unwrap();
    std::fs::copy(fixture(Fixture::MultiMkv), &mkv).unwrap();
    let st = state(d.path()).await;
    st.allow(&[mp4.clone(), mkv.clone()]);
    let p = st.preview_source(&mp4).await.unwrap();
    assert!(p.direct_url.as_deref().is_some_and(|u| u.starts_with("http://127.0.0.1:")));
    let p = st.preview_source(&mkv).await.unwrap();
    assert!(p.direct_url.is_none(), "mkv needs a proxy");
    let url = st.ensure_proxy(&mkv, rmedia_core::preview::ProxyCodec::H264, &|_| {}).await.unwrap();
    assert!(url.starts_with("http://127.0.0.1:"));
    let jpeg = st.frame_at(&mkv, 2.0, 120).await.unwrap();
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    let thumbs = st.thumbnails(&mkv, 4).await.unwrap();
    assert!(thumbs.len() == 4 && thumbs[0].starts_with("data:image/jpeg;base64,"));
}

/// SC-008: the same queue run through the app and exported to `rmedia batch` gives identical files.
#[tokio::test(flavor = "multi_thread")]
async fn gui_and_cli_outputs_are_identical() {
    require_ffmpeg!();
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mp4");
    std::fs::copy(fixture(Fixture::Gop50Mp4), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));
    let gui_out = d.path().join("gui");
    let manifest = json!({"version":1,"defaults":{"output_dir": gui_out},"videos":[{"input": src, "clips":[
        {"start":"0:01","end":"0:03","name":"fast"},
        {"start":"0:10.5","duration":2,"name":"exact","options":{"mode":"accurate"}}]}]});

    let plan = st.plan(&manifest).await.unwrap();
    assert!(plan.issues.is_empty(), "{:?}", plan.issues);
    let sink = Arc::new(Collect::default());
    let summary = st.run(&plan.run_id, sink.clone()).await.unwrap();
    assert_eq!(summary.succeeded, 2, "{summary:?}");
    assert!(sink.0.lock().unwrap().iter().any(|e| matches!(e, Event::JobProgress { .. })));

    // Export (via the save-dialog allow list), point it at another folder, run the CLI.
    let export = d.path().join("queue.json");
    st.allowed.lock().unwrap().allow_save(&export);
    st.export_manifest(&manifest, &export).unwrap();
    let cli_out = d.path().join("cli");
    let text = std::fs::read_to_string(&export)
        .unwrap()
        .replace(&*gui_out.to_string_lossy(), &cli_out.to_string_lossy());
    std::fs::write(&export, text).unwrap();
    let o = Command::new(cli_bin())
        .arg("batch")
        .arg(&export)
        .arg("-q")
        .env("RMEDIA_STATE_DIR", d.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));

    for job in &summary.jobs {
        let JobOutcome::Succeeded { output, .. } = &job.outcome else { panic!() };
        let twin = cli_out.join(output.file_name().unwrap());
        assert_eq!(sha256(output), sha256(&twin), "{} differs between app and CLI", output.display());
    }
}

/// Security review H1: the page cannot choose the engine executable through settings.
#[tokio::test(flavor = "multi_thread")]
async fn settings_from_the_page_cannot_set_engine_paths() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path()).await;
    let mut s = st.get_settings();
    s.ffmpeg_path = Some("/bin/sh".into());
    s.gifsicle_path = Some("/bin/sh".into());
    s.gifski_path = Some("/bin/sh".into());
    s.ffprobe_path = Some("/bin/sh".into());
    s.jobs = Some(3);
    st.set_settings(s).unwrap();
    let now = st.get_settings();
    assert_eq!((now.ffmpeg_path, now.ffprobe_path), (None, None));
    assert_eq!(
        (now.gifsicle_path, now.gifski_path),
        (None, None),
        "GIF engine paths are not taken from the page"
    );
    assert!(
        st.set_engine_path(Some("/bin/sh".into())).await.is_err(),
        "only a program named ffmpeg is accepted"
    );
}

/// Security L3: a program named ffmpeg must also say it is ffmpeg (`-version`), as the GIF
/// engines must, and so must the ffprobe next to it. Nothing is saved otherwise.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_ffmpeg_must_identify_itself() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path()).await;
    let tool = |dir: &str, name: &str, banner: &str| {
        let folder = d.path().join(dir);
        std::fs::create_dir_all(&folder).unwrap();
        let p = folder.join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho '{banner}'\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let ok_probe = |dir: &str| tool(dir, "ffprobe", "ffprobe version 7.1 Copyright (c) 2007-2024");

    let impostor = tool("a", "ffmpeg", "hello");
    ok_probe("a");
    let err = st.set_engine_path(Some(impostor)).await.unwrap_err();
    assert!(err.contains("ffmpeg version"), "{err}");

    let ffmpeg = tool("b", "ffmpeg", "ffmpeg version 7.1 Copyright (c) 2000-2024");
    tool("b", "ffprobe", "hello");
    let err = st.set_engine_path(Some(ffmpeg)).await.unwrap_err();
    assert!(err.contains("ffprobe"), "{err}");
    assert_eq!(st.get_settings().ffmpeg_path, None, "nothing saved");

    // Accepted (checked without saving: the settings file is shared by the tests in this process).
    let ffmpeg = tool("c", "ffmpeg", "ffmpeg version 7.1 Copyright (c) 2000-2024");
    let probe = ok_probe("c");
    assert_eq!(rmedia_desktop::ops::check_engine(&ffmpeg).await.unwrap(), probe);
}

/// Security review M1/M4: outputs must stay in chosen folders; lists must be picked as lists;
/// manifests only grant access to video files.
#[tokio::test(flavor = "multi_thread")]
async fn outputs_lists_and_manifests_are_confined() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mp4");
    std::fs::copy(fixture(Fixture::Gop50Mp4), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));

    let outside = json!({"version":1,"defaults":{"output_dir": elsewhere.path()},"videos":[{"input": src, "clips":[{"start":1,"end":2}]}]});
    let plan = st.plan(&outside).await.unwrap();
    assert!(
        plan.issues.iter().any(|i| i.message.contains("outside the folders you chose")),
        "{:?}",
        plan.issues
    );
    let next_to_source = json!({"version":1,"videos":[{"input": src, "clips":[{"start":1,"end":2}]}]});
    assert!(st.plan(&next_to_source).await.unwrap().issues.is_empty());
    st.allow(&[elsewhere.path().to_path_buf()]);
    assert!(st.plan(&outside).await.unwrap().issues.is_empty(), "a picked folder is a valid output");

    let list = d.path().join("clips.txt");
    std::fs::write(&list, "0:01 0:02 x\n").unwrap();
    st.allow(std::slice::from_ref(&list)); // e.g. dropped: still not usable as a list
    assert!(st.load_cliplist(&list, std::slice::from_ref(&src)).is_err());
    st.allow_lists(std::slice::from_ref(&list));
    assert!(st.load_cliplist(&list, std::slice::from_ref(&src)).is_ok());

    let secret = d.path().join("notes.txt");
    let other_video = elsewhere.path().join("b.mp4");
    std::fs::write(&secret, "private").unwrap();
    std::fs::copy(fixture(Fixture::Gop50Mp4), &other_video).unwrap();
    let fresh = state(d.path()).await;
    let manifest = d.path().join("m.json");
    std::fs::write(
        &manifest,
        json!({"version":1,"videos":[{"input": other_video,"clips":[{"start":1}]},{"input": secret,"clips":[{"start":1}]}]}).to_string(),
    )
    .unwrap();
    assert!(fresh.load_manifest(&manifest).await.is_err(), "must be opened with Open manifest…");
    fresh.allow_lists(std::slice::from_ref(&manifest));
    fresh.load_manifest(&manifest).await.unwrap();
    assert!(fresh.probe(&other_video).await.is_ok(), "manifest videos become usable");
    assert!(fresh.probe(&secret).await.is_err(), "non-video entries are not granted");
}

/// Docs review: a JSON export reproduces the app's run, including Settings defaults; and a picked
/// output folder saved in Settings stays usable after a restart (but an unpicked one is refused).
#[tokio::test(flavor = "multi_thread")]
async fn export_carries_settings_defaults_and_saved_output_survives_restart() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mp4");
    std::fs::copy(fixture(Fixture::Gop50Mp4), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));

    let mut s = st.get_settings();
    s.defaults.output_dir = Some(out_dir.path().to_path_buf());
    assert!(st.set_settings(s.clone()).is_err(), "unpicked folder refused");
    st.allow(&[out_dir.path().to_path_buf()]); // as pick_folder does
    s.defaults.mode = Some(rmedia_core::request::Mode::Accurate);
    st.set_settings(s.clone()).unwrap();

    let queue = json!({"version":1,"videos":[{"input": src, "clips":[{"start":1,"end":2}]}]});
    let export = d.path().join("q.json");
    st.allowed.lock().unwrap().allow_save(&export);
    st.export_manifest(&queue, &export).unwrap();
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&export).unwrap()).unwrap();
    assert_eq!(written["defaults"]["mode"], "accurate");
    assert_eq!(written["defaults"]["output_dir"], json!(out_dir.path()));

    // "Restart": a fresh state from the saved settings can plan into the saved folder.
    let restarted = AppState::new(s, d.path().join("cache2")).await.unwrap();
    restarted.allow(std::slice::from_ref(&src));
    let plan = restarted.plan(&queue).await.unwrap();
    assert!(plan.issues.is_empty(), "{:?}", plan.issues);
}

/// The workspace's face model (`cargo xtask fetch-models`), if fetched.
fn yunet() -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../models").join(rmedia_core::models::YUNET);
    p.is_file().then(|| std::fs::canonicalize(p).unwrap())
}

fn cpu(reframe: Reframe) -> UpscaleOptions {
    UpscaleOptions { tier: TierChoice::Cpu, reframe, ..UpscaleOptions::default() }
}

/// T083: the presets the view offers.
#[tokio::test(flavor = "multi_thread")]
async fn presets_are_listed_with_the_default() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path()).await;
    let list = st.list_presets();
    assert_eq!(list["default"], "phone-fill");
    let ids: Vec<&str> =
        list["presets"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert!(ids.len() >= 7 && ids.contains(&"phone-fill") && ids.contains(&"reddit-916"), "{ids:?}");
    assert!(list["presets"][0]["devices"].is_array() && list["problems"].is_array());
}

/// T083: the before/after still is served by the media server; only opened sources qualify.
#[tokio::test(flavor = "multi_thread")]
async fn upscale_preview_serves_two_pngs_for_opened_sources_only() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mp4");
    std::fs::copy(fixture(Fixture::TinySource), &src).unwrap();
    let st = state(d.path()).await;
    let opts = cpu(Reframe::Blur);
    let err = st.upscale_preview(&src, None, 1.0, &opts).await.unwrap_err();
    assert!(err.contains("was not opened"), "{err}");
    st.allow(std::slice::from_ref(&src));
    let p = st.upscale_preview(&src, None, 1.0, &opts).await.unwrap();
    assert_eq!(p.size, (1080, 2340));
    assert!(!p.approximate && !p.in_fallback);
    for url in [&p.before, &p.after] {
        assert!(url.starts_with("http://127.0.0.1:"), "{url}");
        let (head, body) = http_get(url).await;
        assert!(
            head.starts_with("HTTP/1.1 200") && head.to_ascii_lowercase().contains("content-type: image/png"),
            "{head}"
        );
        assert_eq!(&body[..8], b"\x89PNG\r\n\x1a\n");
    }
    // The page never gets a filesystem path: stills live in the app cache.
    assert!(!p.before.contains(&*d.path().to_string_lossy()));
    let range = Some(RangeArg { start: 0.5, end: Some(2.0) });
    assert!(st.upscale_preview(&src, range, 2.5, &opts).await.unwrap_err().contains("outside"));
    for bad in [f64::NAN, f64::INFINITY, -1.0, 1e300] {
        assert!(
            st.upscale_preview(&src, None, bad, &opts).await.unwrap_err().contains("invalid time"),
            "{bad}"
        );
        let range = Some(RangeArg { start: 0.0, end: Some(bad) });
        assert!(st.upscale_preview(&src, range, 1.0, &opts).await.is_err(), "{bad}");
    }
}

/// Minimal HTTP GET against the local media server: (status line and headers, body).
async fn http_get(url: &str) -> (String, Vec<u8>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut s = tokio::net::TcpStream::connect(host).await.unwrap();
    s.write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (String::from_utf8_lossy(&buf[..split]).into_owned(), buf[split + 4..].to_vec())
}

/// T083: the desktop analysis reports progress, shares the CLI's cache, and can be cancelled.
#[tokio::test(flavor = "multi_thread")]
async fn analysis_reports_progress_shares_the_cli_cache_and_cancels() {
    require_ffmpeg!();
    let Some(model) = yunet() else {
        eprintln!("skipped: the YuNet model is not in models/ (cargo xtask fetch-models)");
        return;
    };
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("land.mp4");
    std::fs::copy(fixture(Fixture::MovingMarker), &src).unwrap();
    let st = state(d.path()).await;
    // `<cache root>/models` is searched by the app and the CLI alike; the settings file is
    // shared by every test of this process, so it is left alone.
    let models = rmedia_core::settings::cache_root().unwrap().join("models");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::copy(&model, models.join(rmedia_core::models::YUNET)).unwrap();
    st.allow(std::slice::from_ref(&src));

    // A cancelled analysis stops promptly.
    let id = "cancel-me".to_string();
    let started = std::time::Instant::now();
    let smart = cpu(Reframe::Smart);
    let (r, ()) = tokio::join!(st.analyze_reframe(id.clone(), &src, None, &smart, &|_| {}), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        st.cancel_analysis(&id);
    });
    assert!(r.unwrap_err().to_lowercase().contains("cancel"));
    assert!(started.elapsed().as_secs_f64() < 2.5, "{:?}", started.elapsed());
    // A forced tier that is not available here does not stop the analysis (it is tier-free).
    let ai = UpscaleOptions { tier: TierChoice::Ai, ..cpu(Reframe::Smart) };
    let first = st.analyze_reframe("ai".into(), &src, None, &ai, &|_| {});
    let second = async {
        // A newer analysis cancels the older one: the view shows one source at a time.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        st.analyze_reframe("newer".into(), &src, None, &cpu(Reframe::Smart), &|_| {}).await
    };
    let (first, second) = tokio::join!(first, second);
    assert!(first.unwrap_err().to_lowercase().contains("cancel"));
    assert!(second.unwrap().analysis.is_some());

    let events = Mutex::new(Vec::new());
    let a = st
        .analyze_reframe("a1".into(), &src, None, &cpu(Reframe::Smart), &|e| events.lock().unwrap().push(e))
        .await
        .unwrap()
        .analysis
        .expect("a landscape source is analysed");
    assert!(a.path.len() > 100 && a.crop.0 < a.source_size.0);
    let events = events.into_inner().unwrap();
    assert!(matches!(events.last(), Some(AnalysisEvent::Done)), "{events:?}");
    assert!(events.iter().any(|e| matches!(e, AnalysisEvent::Progress { .. })));

    // The CLI's dry run of the same job finds the analysis in the shared cache.
    let o = Command::new(cli_bin())
        .args(["upscale", "--tier", "cpu", "--dry-run", "--json"])
        .arg(&src)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let plan: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(plan["jobs"][0]["upscale"]["reframe_analysis"]["cache"], "hit", "{plan}");

    // The preview now follows the path instead of the centred guess.
    let p = st.upscale_preview(&src, None, 3.0, &cpu(Reframe::Smart)).await.unwrap();
    assert!(!p.approximate, "{p:?}");
}

/// Security: the models folder is chosen in Rust only, never by the page.
#[tokio::test(flavor = "multi_thread")]
async fn settings_from_the_page_cannot_set_the_models_folder() {
    let d = tempfile::tempdir().unwrap();
    let st = state(d.path()).await;
    let mut s = st.get_settings();
    s.models_dir = Some("/tmp/evil".into());
    st.set_settings(s).unwrap();
    assert_eq!(st.get_settings().models_dir, None);
    st.set_models_dir(Some(d.path().to_path_buf())).unwrap();
    assert_eq!(st.get_settings().models_dir.as_deref(), Some(d.path()));
    st.set_models_dir(None).unwrap();
    assert_eq!(st.get_settings().models_dir, None);
}

/// FR-022: an upscale queue run in the app and exported to `rmedia batch` gives identical files.
#[tokio::test(flavor = "multi_thread")]
async fn upscale_queue_and_exported_manifest_give_identical_outputs() {
    require_ffmpeg!();
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mp4");
    std::fs::copy(fixture(Fixture::TinySource), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));
    let gui_out = d.path().join("gui");
    let full = |reframe: &str| json!({"preset":"phone-fill","reframe":reframe,"tier":"cpu","hdr":"sdr","motion":"normal"});
    let manifest = json!({"version":1,"defaults":{"output_dir": gui_out},"videos":[{"input": src, "clips":[
        {"start":0.5,"end":2,"options":{"upscale": full("center")}},
        {"start":0,"end":"end","options":{"upscale": full("blur")}},
        {"start":1,"end":2,"name":"plain"}]}]});

    let plan = st.plan(&manifest).await.unwrap();
    assert!(!plan.has_errors(), "{:?}", plan.issues);
    let summary = st.run(&plan.run_id, Arc::new(Collect::default())).await.unwrap();
    assert_eq!(summary.succeeded, 3, "{summary:?}");

    let export = d.path().join("queue.json");
    st.allowed.lock().unwrap().allow_save(&export);
    st.export_manifest(&manifest, &export).unwrap();
    let cli_out = d.path().join("cli");
    let text = std::fs::read_to_string(&export)
        .unwrap()
        .replace(&*gui_out.to_string_lossy(), &cli_out.to_string_lossy());
    std::fs::write(&export, text).unwrap();
    let o = Command::new(cli_bin())
        .arg("batch")
        .arg(&export)
        .arg("-q")
        .env("RMEDIA_STATE_DIR", d.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    for job in &summary.jobs {
        let JobOutcome::Succeeded { output, .. } = &job.outcome else { panic!() };
        let twin = cli_out.join(output.strip_prefix(&gui_out).unwrap());
        assert_eq!(sha256(output), sha256(&twin), "{} differs between app and CLI", output.display());
    }
}

// --- feature 003: the GIF view ------------------------------------------------------------------

/// T066: targets, the estimate's single flight and scratch, outputs, and `plan`/`run` with `gif`.
#[tokio::test(flavor = "multi_thread")]
async fn gif_targets_estimates_and_outputs() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("land.mp4");
    std::fs::copy(fixture(Fixture::Land6), &src).unwrap();
    // A stale estimate folder from a crash is removed at startup.
    std::fs::create_dir_all(d.path().join("cache/gif-estimates/rmedia-sample-1-2")).unwrap();
    let st = state(d.path()).await;
    assert!(!d.path().join("cache/gif-estimates/rmedia-sample-1-2").exists(), "stale scratch cleaned");

    let targets = st.list_gif_targets();
    assert_eq!(targets["default"], "reddit-post");
    assert!(targets["targets"].as_array().unwrap().iter().any(|t| t["id"] == "reddit-comment"));

    let opts = rmedia_core::gif::GifOptions { width: Some(320), ..Default::default() };
    let none = |_e: AnalysisEvent| {};
    assert!(
        st.gif_estimate("e0".into(), &src, None, &opts, &none).await.unwrap_err().contains("was not opened")
    );
    st.allow(std::slice::from_ref(&src));
    // The core re-checks the page's options.
    let bad = rmedia_core::gif::GifOptions { width: Some(5000), ..Default::default() };
    assert!(st.gif_estimate("e1".into(), &src, None, &bad, &none).await.unwrap_err().contains("width 5000"));

    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = events.clone();
    let on = move |e: AnalysisEvent| seen.lock().unwrap().push(format!("{e:?}"));
    let e = st
        .gif_estimate("e2".into(), &src, Some(RangeArg { start: 0.0, end: Some(3.0) }), &opts, &on)
        .await
        .unwrap();
    assert!(e.estimate["bytes"].as_u64().is_some_and(|b| b > 0), "{:?}", e.estimate);
    assert_eq!(e.estimate["from"], "search", "reddit-post has a budget");
    assert!(events.lock().unwrap().last().is_some_and(|l| l.contains("Done")));
    let leftovers = std::fs::read_dir(d.path().join("cache/gif-estimates")).map_or(0, |r| r.count());
    assert_eq!(leftovers, 0, "the sample folder is removed");

    // Single flight: a second estimate cancels the first.
    let st = Arc::new(st);
    let (a, b) = (st.clone(), st.clone());
    let (s1, s2) = (src.clone(), src.clone());
    let slow = rmedia_core::gif::GifOptions { width: Some(720), ..Default::default() };
    let first = tokio::spawn(async move { a.gif_estimate("slow".into(), &s1, None, &slow, &|_| {}).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let second = b.gif_estimate("next".into(), &s2, None, &opts, &|_| {}).await;
    assert!(second.is_ok(), "{second:?}");
    let first = first.await.unwrap();
    assert!(first.is_err_and(|e| e.to_lowercase().contains("cancel")), "the first estimate was cancelled");

    // open_output serves only this app's committed outputs.
    assert!(st.open_output("no-run", 1).await.is_err());
    let out = d.path().join("gifs");
    let manifest = json!({"version":1,"defaults":{"output_dir": out, "gif": {"width": 320, "budget": null}},
        "videos":[{"input": src, "clips":[{"start":0,"end":2}]}]});
    let plan = st.plan(&manifest).await.unwrap();
    assert!(plan.issues.is_empty(), "{:?}", plan.issues);
    assert_eq!(plan.jobs[0].kind(), "gif");
    let summary = st.run(&plan.run_id, Arc::new(Collect::default())).await.unwrap();
    assert_eq!(summary.succeeded, 1, "{summary:?}");
    let info = st.open_output(&plan.run_id, summary.jobs[0].id).await.unwrap();
    assert_eq!((info.kind, info.width), ("image", 320));
    let (head, body) = http_get(&info.url).await;
    assert!(head.contains("image/gif") && body.starts_with(b"GIF89a"), "{head}");
    #[cfg(unix)]
    {
        let JobOutcome::Succeeded { output, .. } = &summary.jobs[0].outcome else { panic!() };
        let real = output.with_extension("real.gif");
        std::fs::rename(output, &real).unwrap();
        std::os::unix::fs::symlink(&real, output).unwrap();
        assert!(st.open_output(&plan.run_id, summary.jobs[0].id).await.is_err(), "a symlink is refused");
    }
}

/// T071 (SC-007's output half): a desktop GIF run, its exported manifest, and a CLI `batch` of
/// it give byte-identical GIFs (built-in engine).
#[tokio::test(flavor = "multi_thread")]
async fn gif_queue_and_exported_manifest_give_identical_outputs() {
    require_ffmpeg!();
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("land.mp4");
    std::fs::copy(fixture(Fixture::Land6), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));
    let gui_out = d.path().join("gui");
    let manifest = json!({"version":1,"defaults":{"output_dir": gui_out},"videos":[{"input": src, "clips":[
        {"start":0,"end":3,"options":{"gif":{"target":"reddit-comment","engine":"builtin","width":320}}},
        {"start":2,"end":5,"options":{"gif":{"engine":"builtin","shape":"1:1","framing":"blur","budget":null}}}]}]});
    let plan = st.plan(&manifest).await.unwrap();
    assert!(plan.issues.is_empty(), "{:?}", plan.issues);
    let summary = st.run(&plan.run_id, Arc::new(Collect::default())).await.unwrap();
    assert_eq!(summary.succeeded, 2, "{summary:?}");

    let export = d.path().join("queue.json");
    st.allowed.lock().unwrap().allow_save(&export);
    st.export_manifest(&manifest, &export).unwrap();
    let cli_out = d.path().join("cli");
    let text = std::fs::read_to_string(&export)
        .unwrap()
        .replace(&*gui_out.to_string_lossy(), &cli_out.to_string_lossy());
    std::fs::write(&export, text).unwrap();
    let o = Command::new(cli_bin())
        .arg("batch")
        .arg(&export)
        .arg("-q")
        .env("RMEDIA_STATE_DIR", d.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    for job in &summary.jobs {
        let JobOutcome::Succeeded { output, .. } = &job.outcome else { panic!() };
        let twin = cli_out.join(output.file_name().unwrap());
        assert_eq!(sha256(output), sha256(&twin), "{} differs between app and CLI", output.display());
    }
}

/// Feature 004, T045 (FR-019): a desktop queue with smart clips, one of them strict, exported as
/// JSON and as CSV and run by `rmedia batch`, gives byte-identical outputs to the app's run.
#[tokio::test(flavor = "multi_thread")]
async fn smart_parity() {
    if !rmedia_testkit::require_engine(&["libx264", "aac"]) {
        return;
    }
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("match.mp4");
    std::fs::copy(fixture(Fixture::SmartMp4), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));
    let gui_out = d.path().join("gui");
    let manifest = json!({"version":1,"defaults":{"output_dir": gui_out, "mode":"smart"},"videos":[{"input": src, "clips":[
        {"start":3.32,"end":20.72},
        {"start":21.32,"end":26.72,"options":{"smart_fallback":false}},
        {"start":1,"end":3,"options":{"mode":"accurate"}}]}]});
    let plan = st.plan(&manifest).await.unwrap();
    assert!(plan.issues.is_empty(), "{:?}", plan.issues);
    let smart: Vec<_> = plan.jobs.iter().map(|j| j.smart.as_ref().map(|s| (s.mode, s.strict))).collect();
    use rmedia_core::request::Mode;
    assert_eq!(smart, [Some((Mode::Smart, false)), Some((Mode::Smart, true)), None]);
    let summary = st.run(&plan.run_id, Arc::new(Collect::default())).await.unwrap();
    assert_eq!(summary.succeeded, 3, "{summary:?}");

    for name in ["queue.json", "queue.csv"] {
        let export = d.path().join(name);
        st.allowed.lock().unwrap().allow_save(&export);
        st.export_manifest(&manifest, &export).unwrap();
        let cli_out = d.path().join(format!("cli-{name}"));
        let text = std::fs::read_to_string(&export).unwrap();
        if name.ends_with("csv") {
            assert!(text.starts_with("input,start,end,duration,name,mode,smart_fallback,output\n"), "{text}");
        }
        std::fs::write(&export, text.replace(&*gui_out.to_string_lossy(), &cli_out.to_string_lossy()))
            .unwrap();
        let o = Command::new(cli_bin())
            .arg("batch")
            .arg(&export)
            .arg("-q")
            .env("RMEDIA_STATE_DIR", d.path())
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        for job in &summary.jobs {
            let JobOutcome::Succeeded { output, .. } = &job.outcome else { panic!() };
            let twin = cli_out.join(output.file_name().unwrap());
            assert_eq!(
                sha256(output),
                sha256(&twin),
                "{name}: {} differs between app and CLI",
                output.display()
            );
        }
    }
}

/// Feature 004, T047 (contracts/tauri-commands.md): the whole-file keyframe index, cached per
/// source by path, size and modification time; only opened sources; cancellable.
#[tokio::test(flavor = "multi_thread")]
async fn keyframes_index_cache_and_cancel() {
    if !rmedia_testkit::require_engine(&["libx264"]) {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("match.mp4");
    std::fs::copy(fixture(Fixture::SmartMp4), &src).unwrap();
    let st = state(d.path()).await;

    let err = st.keyframes("k0".into(), &src).await.unwrap_err();
    assert!(err.contains("was not opened"), "{err}");
    st.allow(std::slice::from_ref(&src));

    let index = st.keyframes("k1".into(), &src).await.unwrap();
    let ticks: Vec<f64> = index.keyframes.iter().map(|k| k.at.as_secs_f64()).collect();
    assert_eq!(ticks, (0..15).map(|i| f64::from(i) * 2.0).collect::<Vec<_>>(), "2 s GOPs");
    assert!(!index.truncated && index.window.is_none());

    // Same path, size and time: served from the cache (the bytes are not read again).
    let (len, mtime) = {
        let m = std::fs::metadata(&src).unwrap();
        (m.len(), m.modified().unwrap())
    };
    let set_mtime = |t: std::time::SystemTime| {
        std::fs::File::options().write(true).open(&src).unwrap().set_modified(t).unwrap();
    };
    std::fs::write(&src, vec![0u8; len as usize]).unwrap();
    set_mtime(mtime);
    assert_eq!(st.keyframes("k2".into(), &src).await.unwrap(), index);
    // A new modification time invalidates it: the (now unreadable) file is read again.
    set_mtime(mtime + std::time::Duration::from_secs(5));
    assert!(st.keyframes("k3".into(), &src).await.is_err());

    // Cancelled while it runs.
    std::fs::copy(fixture(Fixture::SmartMp4), &src).unwrap();
    let st = Arc::new(st);
    let task = tokio::spawn({
        let st = st.clone();
        let src = src.clone();
        async move { st.keyframes("k4".into(), &src).await }
    });
    while !task.is_finished() {
        st.cancel_keyframes("k4");
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    let err = task.await.unwrap().unwrap_err();
    assert!(err.contains("cancelled"), "{err}");
}

/// Item 27: at most two uncached keyframe scans run at once; the others wait for a slot (and
/// still finish), so a page that keeps asking cannot start any number of ffprobe scans.
#[tokio::test(flavor = "multi_thread")]
async fn keyframe_scans_are_capped() {
    if !rmedia_testkit::require_engine(&["libx264"]) {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let srcs: Vec<_> = (0..5)
        .map(|i| {
            let p = d.path().join(format!("v{i}.mp4"));
            std::fs::copy(fixture(Fixture::SmartMp4), &p).unwrap();
            p
        })
        .collect();
    let st = Arc::new(state(d.path()).await);
    st.allow(&srcs);
    let tasks: Vec<_> = srcs
        .iter()
        .enumerate()
        .map(|(i, src)| {
            let (st, src) = (st.clone(), src.clone());
            tokio::spawn(async move { st.keyframes(format!("c{i}"), &src).await })
        })
        .collect();
    let mut most = 0;
    while !tasks.iter().all(|t| t.is_finished()) {
        most = most.max(st.keyframe_scans());
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    for t in tasks {
        assert_eq!(t.await.unwrap().unwrap().keyframes.len(), 15);
    }
    assert!((1..=2).contains(&most), "{most} scans at once");
    assert_eq!(st.keyframe_scans(), 0);

    // A request waiting for a slot can be cancelled.
    let busy: Vec<_> = (0..2)
        .map(|i| {
            let st = st.clone();
            let p = d.path().join(format!("w{i}.mp4"));
            std::fs::copy(fixture(Fixture::SmartMp4), &p).unwrap();
            st.allow(std::slice::from_ref(&p));
            tokio::spawn(async move { st.keyframes(format!("w{i}"), &p).await })
        })
        .collect();
    let extra = d.path().join("w2.mp4");
    std::fs::copy(fixture(Fixture::SmartMp4), &extra).unwrap();
    st.allow(std::slice::from_ref(&extra));
    let waiting = tokio::spawn({
        let st = st.clone();
        async move { st.keyframes("w2".into(), &extra).await }
    });
    while !waiting.is_finished() {
        st.cancel_keyframes("w2");
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    assert!(waiting.await.unwrap().unwrap_err().contains("cancelled"));
    for t in busy {
        t.await.unwrap().unwrap();
    }
}

/// Feature 004, T048: `smart_plan` gives the CLI dry run's `smart` block for the same range; a
/// fallback source gives its reason; a newer call cancels the older one.
#[tokio::test(flavor = "multi_thread")]
async fn smart_plan_matches_the_cli() {
    if !rmedia_testkit::require_engine(&["libx264", "aac"]) {
        return;
    }
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let (src, open_gop) = (d.path().join("match.mp4"), d.path().join("open.mp4"));
    std::fs::copy(fixture(Fixture::SmartMp4), &src).unwrap();
    std::fs::copy(fixture(Fixture::OpenGop), &open_gop).unwrap();
    let st = state(d.path()).await;
    st.allow(&[src.clone(), open_gop.clone()]);
    let range = |start, end| RangeArg { start, end: Some(end) };
    let none = rmedia_core::request::PartialOptions::default();

    for (path, start, end) in [(&src, 3.32, 20.72), (&open_gop, 1.32, 6.72)] {
        let summary =
            st.smart_plan(path, range(start, end), &none).await.unwrap().summary.expect("a summary");
        let o = Command::new(cli_bin())
            .args([
                "clip",
                "--mode",
                "smart",
                "--dry-run",
                "--json",
                "-s",
                &start.to_string(),
                "-e",
                &end.to_string(),
            ])
            .arg(path)
            .env("RMEDIA_STATE_DIR", d.path())
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
        let doc: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(serde_json::to_value(&summary).unwrap(), doc["jobs"][0]["smart"], "{}", path.display());
    }
    let fallback = st.smart_plan(&open_gop, range(1.32, 6.72), &none).await.unwrap();
    assert_eq!(fallback.summary.unwrap().fallback, Some(rmedia_core::smart::FallbackReason::OpenGop));
    let [notice] = fallback.notices.as_slice() else { panic!("{:?}", fallback.notices) };
    assert!(notice.message.contains("open GOPs"), "{}", notice.message);

    // Strict: the reason is an error.
    let strict = rmedia_core::request::PartialOptions { smart_fallback: Some(false), ..Default::default() };
    let err = st.smart_plan(&open_gop, range(1.32, 6.72), &strict).await.unwrap_err();
    assert!(err.contains("open GOPs"), "{err}");

    // A newer call cancels the older one.
    let (older, newer) = tokio::join!(
        st.smart_plan(&src, range(3.32, 20.72), &none),
        st.smart_plan(&src, range(4.0, 20.0), &none)
    );
    assert!(older.unwrap_err().contains("cancelled"));
    assert_eq!(newer.unwrap().summary.unwrap().copy.map(|p| p.frames), Some(400));
}

/// Issue #37: the app's folder scan never offers rmedia's own output folders (`clips/`,
/// `upscaled/`, `gifs/`) as sources, whatever the page sends.
#[tokio::test]
async fn folder_scans_skip_the_output_folders() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("lib");
    for dir in ["", "clips", "upscaled", "gifs", "Gifs/deeper"] {
        std::fs::create_dir_all(lib.join(dir)).unwrap();
        std::fs::copy(fixture(Fixture::Gop50Mp4), lib.join(dir).join("v.mp4")).unwrap();
    }
    let s = state(d.path()).await;
    s.allow(std::slice::from_ref(&lib));
    let r = s.scan("s1".into(), vec![lib.clone()], Default::default(), &|_| {}).await.unwrap();
    let found: Vec<_> = r.videos.iter().map(|v| v.path.strip_prefix(&lib).unwrap().to_path_buf()).collect();
    assert_eq!(found, [PathBuf::from("v.mp4")]);
    assert_eq!(r.excluded_named.len(), 4, "{:?}", r.excluded_named);
}

/// Feature 005, T039 (SC-007): the app lists the CLI's video targets, plans the CLI's `fit`
/// block for the same manifest, reports the fit in the run's outcome, and returns a range that
/// is too long as a plan issue.
#[tokio::test(flavor = "multi_thread")]
async fn fit_targets_plans_and_outcomes_match_the_cli() {
    use rmedia_core::error::IssueCode;
    use rmedia_core::event::JobMeasure;
    if !rmedia_testkit::require_engine(&["libx264", "aac"]) {
        return;
    }
    if !cli_bin().is_file() {
        panic!("build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("busy.mp4");
    std::fs::copy(fixture(Fixture::FitBusy), &src).unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));
    let cli = |args: &[&str]| {
        let o = Command::new(cli_bin()).args(args).env("RMEDIA_STATE_DIR", d.path()).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
        let text = String::from_utf8(o.stdout).unwrap();
        text.lines().find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).expect("a JSON document")
    };

    // The targets.
    let mut app = st.list_fit_targets();
    assert_eq!(app["default"], "reddit-video");
    app.as_object_mut().unwrap().remove("default");
    let mut listed = cli(&["clip", "--list-fit-targets", "--json"]);
    let doc = listed.as_object_mut().unwrap();
    assert_eq!((doc.remove("schema"), doc.remove("type")), (Some(json!(1)), Some(json!("fit_targets"))));
    assert_eq!(app, listed);

    // The plan's fit block equals the CLI's dry run of the same manifest.
    let out = d.path().join("fit");
    let manifest = json!({"version":1,"defaults":{"output_dir": out,
        "fit": {"target": "reddit-video", "max_size": "3MB"}},
        "videos":[{"input": src, "clips":[{"start":2,"end":8}]}]});
    let plan = st.plan(&manifest).await.unwrap();
    assert!(plan.issues.is_empty(), "{:?}", plan.issues);
    let fit = plan.jobs[0].fit.clone().expect("a fit block");
    assert_eq!((fit.cap, fit.passes), (3_000_000, 2), "{fit:?}");
    let file = d.path().join("m.json");
    std::fs::write(&file, manifest.to_string()).unwrap();
    let doc = cli(&["batch", &file.to_string_lossy(), "--dry-run", "--json"]);
    assert_eq!(serde_json::to_value(&fit).unwrap(), doc["jobs"][0]["fit"]);

    // The run's outcome carries the fit.
    let summary = st.run(&plan.run_id, Arc::new(Collect::default())).await.unwrap();
    let JobOutcome::Succeeded { output, measure: JobMeasure::Clip { fit: Some(f), .. } } =
        &summary.jobs[0].outcome
    else {
        panic!("{:?}", summary.jobs[0].outcome)
    };
    let bytes = std::fs::metadata(output).unwrap().len();
    assert!(f.bytes == bytes && bytes <= f.cap, "{bytes} of {}", f.cap);

    // Too long for the limit, without trimming: a plan issue, not an error of the call.
    let long = json!({"version":1,"defaults":{"output_dir": out, "fit": {"max_length": 3}},
        "videos":[{"input": src, "clips":[{"start":0,"end":8}]}]});
    let plan = st.plan(&long).await.unwrap();
    assert!(plan.issues.iter().any(|i| i.code == IssueCode::RangeTooLong), "{:?}", plan.issues);

    // The clip panel's prediction: the same block as the queue's plan, refusals as issues.
    let opts = |fit: serde_json::Value| -> rmedia_core::request::PartialOptions {
        serde_json::from_value(json!({ "fit": fit })).unwrap()
    };
    let budget = opts(json!({"target": "reddit-video", "max_size": "3MB"}));
    let r = st.fit_plan(&src, RangeArg { start: 2.0, end: Some(8.0) }, &budget).await.unwrap();
    assert!(r.issues.is_empty(), "{:?}", r.issues);
    assert_eq!(r.fit.as_ref(), Some(&fit));
    let r = st
        .fit_plan(&src, RangeArg { start: 0.0, end: Some(8.0) }, &opts(json!({"max_length": 3})))
        .await
        .unwrap();
    assert!(r.fit.is_none() && r.issues.iter().any(|i| i.code == IssueCode::RangeTooLong), "{r:?}");
    let trim = opts(json!({"max_length": 3, "allow_trim": true}));
    let r = st.fit_plan(&src, RangeArg { start: 0.0, end: Some(8.0) }, &trim).await.unwrap();
    assert_eq!(r.fit.as_ref().and_then(|f| f.trimmed_from), Some(8.0), "{r:?}");
    assert!(r.notices.iter().any(|n| n.code == IssueCode::FitTrimmed), "{:?}", r.notices);
    let other = d.path().join("other.mp4");
    std::fs::copy(&src, &other).unwrap();
    let err = st.fit_plan(&other, RangeArg { start: 0.0, end: Some(2.0) }, &budget).await.unwrap_err();
    assert!(err.contains("was not opened"), "{err}");
}

// --- 006 cut lists (T055) -------------------------------------------------------------------

/// The OTIO dissolve sample on the 25 fps timecode fixture: two clips, one a dissolve.
const DISSOLVE_EDL: &str = "TITLE: dissolve test\nFCM: NON-DROP FRAME\n\
001  AX V C 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n* FROM CLIP NAME: a.mkv\n\
002  AX V C 01:00:03:00 01:00:03:00 01:00:01:00 01:00:01:00\n\
002  AX V D 010 01:00:05:05 01:00:06:00 01:00:01:00 01:00:02:00\n* FROM CLIP NAME: a.mkv\n* TO CLIP NAME: a.mkv\n";

/// Each job's output file name, start and end, in order.
fn job_spans(jobs: &[serde_json::Value]) -> Vec<(String, f64, f64)> {
    jobs.iter()
        .map(|j| {
            (
                Path::new(j["output"].as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned(),
                j["requested"]["start"].as_f64().unwrap(),
                j["requested"]["end"].as_f64().unwrap(),
            )
        })
        .collect()
}

/// The CLI's dry-run jobs for `args`.
fn cli_jobs(dir: &Path, args: &[&str]) -> Vec<(String, f64, f64)> {
    let o = Command::new(cli_bin())
        .arg("clip")
        .args(args)
        .args(["--dry-run", "--json"])
        .env("RMEDIA_STATE_DIR", dir.join("cli-state"))
        .env("RMEDIA_CONFIG_DIR", dir.join("cli-config"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    job_spans(v["jobs"].as_array().unwrap())
}

/// The app's planned jobs for an imported queue.
async fn app_jobs(st: &AppState, manifest: &serde_json::Value) -> Vec<(String, f64, f64)> {
    let plan = st.plan(manifest).await.unwrap();
    assert!(!plan.has_errors(), "{:?}", plan.issues);
    let v = serde_json::to_value(&plan.jobs).unwrap();
    job_spans(v.as_array().unwrap())
}

fn clips_of(manifest: &serde_json::Value) -> Vec<serde_json::Value> {
    manifest["videos"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|v| v["clips"].as_array().unwrap().clone())
        .collect()
}

/// SC-006: chapters and every cut-list kind import as explicit clips with `from` origins, and
/// plan to the same outputs, starts and ends, in the same order, as the CLI's dry run.
#[tokio::test(flavor = "multi_thread")]
async fn cut_list_imports_plan_as_the_cli_does() {
    require_ffmpeg!();
    assert!(cli_bin().is_file(), "build the CLI first (cargo build -p rmedia-cli) or set RMEDIA_CLI_BIN");
    let d = tempfile::tempdir().unwrap();
    let p = |n: &str| d.path().join(n);
    std::fs::copy(fixture(Fixture::Chapters5Mkv), p("ch.mkv")).unwrap();
    std::fs::copy(fixture(Fixture::Tc25Ndf), p("a.mkv")).unwrap();
    std::fs::copy(fixture(Fixture::Gop50Mp4), p("talk.mp4")).unwrap();
    std::fs::write(p("cuts.edl"), DISSOLVE_EDL).unwrap();
    std::fs::write(p("yt.txt"), "0:00 Intro\n0:20 Setup\n0:40 Q&A\n").unwrap();
    std::fs::write(p("llc.csv"), "Start,End,Name\n1.5,4,\"Hello, world\"\n10,,tail\n").unwrap();
    std::fs::write(p("frames.csv"), "Start,End,Name\n25,100,a\n250,,b\n").unwrap();
    std::fs::write(p("clips.txt"), "0:01 0:02 one\n0:05 +2 two\n").unwrap();
    let st = state(d.path()).await;
    st.allow(&[p("ch.mkv"), p("a.mkv"), p("talk.mp4")]);
    st.allow_lists(&[p("cuts.edl"), p("yt.txt"), p("llc.csv"), p("frames.csv"), p("clips.txt")]);
    let s = |n: &str| p(n).to_string_lossy().into_owned();

    // Chapters.
    let imp = st.cut_by_chapters(&[p("ch.mkv")], Some("1-3"), &[]).await.unwrap();
    let m = imp.manifest.unwrap();
    assert_eq!(
        app_jobs(&st, &m).await,
        cli_jobs(d.path(), &[&s("ch.mkv"), "--chapters", "--chapters-select", "1-3"])
    );
    let clips = clips_of(&m);
    assert_eq!(clips[0]["from"]["kind"], "chapter");
    assert_eq!(clips[0]["from"]["number"], 1);
    assert_eq!(imp.cut_lists.len(), 1);

    // Each list kind.
    for (list, kind, src, from_kind) in [
        ("cuts.edl", None, "a.mkv", "edl_event"),
        ("yt.txt", Some("youtube"), "talk.mp4", "list_line"),
        ("llc.csv", None, "talk.mp4", "list_line"),
        ("frames.csv", Some("losslesscut-frames"), "talk.mp4", "list_line"),
        ("clips.txt", None, "talk.mp4", "line"),
    ] {
        let k = kind.map(|k| serde_json::from_value(json!(k)).unwrap());
        let imp = st.load_cut_list(&p(list), k, &[p(src)], None).await.unwrap();
        let m = imp.manifest.unwrap_or_else(|| panic!("{list}: {:?}", imp.edl_sources));
        let mut args = vec![s(src), "--list".into(), s(list)];
        if let Some(k) = kind {
            args.extend(["--list-kind".into(), k.into()]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        assert_eq!(app_jobs(&st, &m).await, cli_jobs(d.path(), &args), "{list}");
        let clips = clips_of(&m);
        assert!(clips.iter().all(|c| c["from"]["kind"] == from_kind), "{list}: {clips:?}");
        if list == "cuts.edl" {
            assert_eq!(clips[1]["from"]["transition"], json!({"kind": "dissolve", "frames": 10}));
            assert_eq!(imp.cut_lists[0].skipped.len(), 1, "the outgoing side of the dissolve");
        }
    }
}

/// An EDL whose sources the videos don't name asks which to cut; naming one cuts its events.
#[tokio::test(flavor = "multi_thread")]
async fn an_edl_with_other_sources_asks_which() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("a.mkv");
    std::fs::copy(fixture(Fixture::Tc25Ndf), &src).unwrap();
    let edl = d.path().join("two.edl");
    std::fs::write(
        &edl,
        "TITLE: two\nFCM: NON-DROP FRAME\n\
         001  AX V C 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n* FROM CLIP NAME: clip_A.mov\n\
         002  BX V C 01:00:03:00 01:00:04:00 01:00:01:00 01:00:02:00\n* FROM CLIP NAME: clip_B.mov\n",
    )
    .unwrap();
    let st = state(d.path()).await;
    st.allow(std::slice::from_ref(&src));
    assert!(
        st.load_cut_list(&edl, None, std::slice::from_ref(&src), None)
            .await
            .unwrap_err()
            .contains("Import cut list")
    );
    st.allow_lists(std::slice::from_ref(&edl));
    let ask = st.load_cut_list(&edl, None, std::slice::from_ref(&src), None).await.unwrap();
    assert!(ask.manifest.is_none());
    assert_eq!(ask.edl_sources, ["clip_A.mov", "clip_B.mov"]);
    let one = st.load_cut_list(&edl, None, std::slice::from_ref(&src), Some("clip_B.mov")).await.unwrap();
    let clips = clips_of(&one.manifest.unwrap());
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0]["from"]["event"], 2);
}

/// `load_manifest` expands `chapters` and `cut_list` videos; a `cut_list` the user didn't open
/// is refused unread (its contents never appear in the error); export then load gives the same
/// queue.
#[tokio::test(flavor = "multi_thread")]
async fn manifests_with_cut_sources_expand_and_guard_their_lists() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let p = |n: &str| d.path().join(n);
    std::fs::copy(fixture(Fixture::Chapters5Mkv), p("ch.mkv")).unwrap();
    std::fs::copy(fixture(Fixture::Gop50Mp4), p("talk.mp4")).unwrap();
    std::fs::create_dir(p("lists")).unwrap();
    // Read, this file's bad line would be quoted in the error.
    std::fs::write(p("lists/yt.txt"), "0:00 Intro\nSECRET-LINE\n").unwrap();
    std::fs::write(
        p("m.json"),
        json!({"version":1,"videos":[{"input":"ch.mkv","chapters":"all"},
                                      {"input":"talk.mp4","cut_list":{"path":"lists/yt.txt","kind":"youtube"}}]})
        .to_string(),
    )
    .unwrap();
    let st = state(d.path()).await;
    st.allow_lists(&[p("m.json")]);
    let err = st.load_manifest(&p("m.json")).await.unwrap_err();
    assert!(err.contains("was not opened") && err.contains("yt.txt"), "{err}");
    assert!(!err.contains("SECRET"), "the list's contents must not be shown: {err}");

    // Opened, its errors (with its lines) are the user's to see; fixed, it expands.
    st.allow_lists(&[p("lists/yt.txt")]);
    let err = st.load_manifest(&p("m.json")).await.unwrap_err();
    assert!(err.contains("yt.txt:2"), "{err}");
    std::fs::write(p("lists/yt.txt"), "0:00 Intro\n0:20 Setup\n0:40 Q&A\n").unwrap();
    let queue = st.load_manifest(&p("m.json")).await.unwrap();
    let videos = queue["videos"].as_array().unwrap();
    assert_eq!(videos[0]["clips"].as_array().unwrap().len(), 5);
    assert_eq!(videos[1]["clips"][2]["name"], "Q&A");
    assert_eq!(videos[1]["clips"][2]["from"]["kind"], "list_line");
    assert!(videos.iter().all(|v| v.get("chapters").is_none() && v.get("cut_list").is_none()), "{queue}");

    // The queue may not carry a cut list for planning: it holds explicit clips only.
    let sneaky =
        json!({"version":1,"videos":[{"input": p("talk.mp4"),"cut_list":{"path": p("lists/yt.txt")}}]});
    assert!(st.plan(&sneaky).await.unwrap_err().contains("can't be read from here"));

    // Export, then load: the same queue, `from` included.
    let export = p("q.json");
    st.allowed.lock().unwrap().allow_save(&export);
    st.export_manifest(&queue, &export).unwrap();
    st.allow_lists(std::slice::from_ref(&export));
    let again = st.load_manifest(&export).await.unwrap();
    assert_eq!(clips_of(&again), clips_of(&queue));

    // Inside a picked folder, a manifest still can't read a file that isn't a cut list (a key,
    // a `.env`), nor probe a path that isn't a video.
    let dir = p("picked");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("id_key"), "PRIVATE-KEY-LINE\n").unwrap();
    std::fs::write(dir.join("notes.dat"), "x").unwrap();
    st.allow(std::slice::from_ref(&dir));
    for (name, video) in [
        ("k.json", json!({"input":"talk.mp4","cut_list":{"path":"picked/id_key","kind":"youtube"}})),
        ("n.json", json!({"input":"picked/notes.dat","chapters":"all"})),
    ] {
        std::fs::write(p(name), json!({"version":1,"videos":[video]}).to_string()).unwrap();
        st.allow_lists(&[p(name)]);
        let err = st.load_manifest(&p(name)).await.unwrap_err();
        assert!(!err.contains("PRIVATE"), "{err}");
        assert!(err.contains("was not opened") || err.contains("only to a video file"), "{err}");
    }

    // A link named like a cut list is judged by the file it points to, and the list is read
    // through the path that was checked (security review 006 Phase 8).
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("id_key"), dir.join("cuts.txt")).unwrap();
        let name = "l.json";
        let video = json!({"input":"talk.mp4","cut_list":{"path":"picked/cuts.txt","kind":"youtube"}});
        std::fs::write(p(name), json!({"version":1,"videos":[video]}).to_string()).unwrap();
        st.allow_lists(&[p(name)]);
        let err = st.load_manifest(&p(name)).await.unwrap_err();
        assert!(!err.contains("PRIVATE"), "{err}");
        assert!(err.contains("was not opened"), "{err}");
    }
}

/// `resolve_time` reads timecode and frame numbers against the source; `parse_time` still
/// refuses them; `chapters` lists a video's chapters.
#[tokio::test(flavor = "multi_thread")]
async fn time_fields_resolve_against_the_source() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("talk.mp4");
    std::fs::copy(fixture(Fixture::Gop50Mp4), &src).unwrap();
    let ch = d.path().join("ch.mkv");
    std::fs::copy(fixture(Fixture::Chapters5Mkv), &ch).unwrap();
    let st = state(d.path()).await;
    assert!(st.resolve_time("00:00:10:12", &src, false, None).await.unwrap_err().contains("was not opened"));
    st.allow(&[src.clone(), ch.clone()]);
    let r = st.resolve_time("00:00:10:12", &src, false, None).await.unwrap();
    assert_eq!((r.seconds, r.frame, r.written.as_deref()), (10.48, Some(262), Some("00:00:10:12")));
    let f = st.resolve_time("+25f", &src, true, None).await.unwrap();
    assert_eq!((f.seconds, f.length), (1.0, true));
    let e = st.resolve_time("end", &src, true, None).await.unwrap();
    assert!(e.to_end && (e.seconds - 60.0).abs() < 0.1, "{e:?}");
    let c = st.resolve_time("1:30", &src, false, None).await.unwrap();
    // A video's start_timecode override moves timecode, as it does when planned.
    let o = st.resolve_time("00:00:10:12", &src, false, Some("00:00:10:00")).await.unwrap();
    assert_eq!((o.seconds, o.frame), (0.48, Some(12)));
    assert!(st.resolve_time("00:00:10:12", &src, false, Some("bad")).await.is_err());
    assert_eq!((c.seconds, c.frame), (90.0, None));
    assert!(rmedia_desktop::ops::parse_time("00:00:10:12").is_err());
    assert!(rmedia_desktop::ops::parse_time("250f").is_err());

    let rows = st.chapters(&ch).await.unwrap();
    assert_eq!(rows.len(), 5);
    assert_eq!((rows[0].number, rows[0].start, rows[0].end), (1, 0.0, 2.0));
    assert!(st.chapters(&src).await.unwrap().is_empty());
}
