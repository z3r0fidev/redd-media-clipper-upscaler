//! T004 (006): the SC-005 guard, written before any 006 type change. Every input form that is
//! valid in 0.5.0 (clip-list times, JSON and CSV manifests with `upscale`, `gif` and `fit`, a
//! single `-s/-e` clip, whole-video `upscale` and `gif`) must plan exactly as before. The
//! snapshots may change only by the `origin` key that T010 adds to each job.

use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::cargo::cargo_bin;
use rmedia_testkit::{Fixture, fixture, require_ffmpeg};
use serde_json::Value;

/// Keys whose values vary between runs or machines.
const VOLATILE: &[&str] = &["run_id", "eta_ms", "speed", "elapsed_ms", "out_time", "seconds", "speed_x"];

/// `rmedia` isolated in `dir`: no user presets or targets, no GPU (the CPU tier everywhere), no
/// gifsicle or gifski (the bundled-ffmpeg GIF path everywhere).
fn rmedia(dir: &Path) -> Command {
    let mut c = Command::new(cargo_bin("rmedia"));
    let none = dir.join("no-driver.json");
    c.env("RMEDIA_STATE_DIR", dir.join("state"))
        .env("RMEDIA_CONFIG_DIR", dir.join("config"))
        .env("RMEDIA_CACHE_DIR", dir.join("cache"))
        .env("VK_DRIVER_FILES", &none)
        .env("VK_ICD_FILENAMES", &none)
        .env("RMEDIA_GIFSICLE", dir.join("no-gifsicle"))
        .env("RMEDIA_GIFSKI", dir.join("no-gifski"));
    c
}

fn copy(kind: Fixture, dir: &Path, name: &str) -> PathBuf {
    let dst = dir.join(name);
    std::fs::copy(fixture(kind), &dst).unwrap();
    dst
}

fn redact(v: &mut Value, dir: &str) {
    match v {
        Value::String(s) => {
            if s.contains(dir) {
                *s = s.replace(dir, "[DIR]");
                if cfg!(windows) {
                    *s = s.replace('\\', "/");
                }
            }
            // Temp names carry the run id: .<stem>.rmedia-<run>-<job>.part
            while let Some(i) = s.find(".rmedia-") {
                let rest = &s[i + 8..];
                match rest.find('-') {
                    Some(j) if !rest.starts_with("[RUN]") => {
                        *s = format!("{}.rmedia~[RUN]{}", &s[..i], &rest[j..])
                    }
                    _ => break,
                }
            }
        }
        Value::Array(a) => {
            // Upscale encodes use the machine's core count (2–8); `--fit` pins `-threads 1`.
            for i in 1..a.len() {
                if a[i - 1] == "-threads" && a[i] != "1" {
                    a[i] = Value::String("[CPUS]".into());
                }
            }
            a.iter_mut().for_each(|x| redact(x, dir));
        }
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                if VOLATILE.contains(&k.as_str()) || k.contains("estimate") {
                    *x = Value::String("[REDACTED]".into());
                } else {
                    redact(x, dir);
                }
            }
        }
        _ => {}
    }
}

/// Runs a dry run with `--json` in `dir` and returns the redacted plan document.
fn plan(dir: &Path, args: &[&str]) -> Value {
    let o = rmedia(dir).args(args).args(["--dry-run", "--json"]).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&o.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&o.stdout)));
    redact(&mut v, &dir.to_string_lossy());
    v
}

/// A clip list using every time form 0.5.0 accepts: seconds, decimals, clock times with `.` and
/// `,`, two- and three-part clocks, a three-part clock with a two-digit fraction (`00:00:09.50`,
/// which 006 must keep as 9.5 s), units, durations and `end`, with comments and a BOM.
#[test]
fn clip_list_every_time_form() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Gop50Mp4, d.path(), "in.mp4");
    let list = d.path().join("clips.txt");
    std::fs::write(
        &list,
        "\u{feff}# every 0.5.0 time form\n\
         1 2 seconds\n\
         2.5 +1.25 decimal_duration\n\
         0:04 0:05.5 two_part\n\
         00:00:06.500 00:00:07,250 three_part\n\
         00:00:09.50 00:00:10.5 two_digit_fraction\n\
         11s 11500ms units\n\
         0h0m12s +1m0.5s units_duration # trailing comment\n\
         58 end to_end\n",
    )
    .unwrap();
    let out = d.path().join("out");
    let doc = plan(
        d.path(),
        &[
            "clip",
            "--mode",
            "accurate",
            "-l",
            list.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
            src.to_str().unwrap(),
        ],
    );
    insta::assert_json_snapshot!("clip_list_every_time_form", doc);
}

#[test]
fn single_clip_fast_and_smart() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::SmartMp4, d.path(), "in.mp4");
    let out = d.path().join("out");
    for (name, mode) in [("single_clip_fast", "fast"), ("single_clip_smart", "smart")] {
        let doc = plan(
            d.path(),
            &[
                "clip",
                "-s",
                "3.3",
                "-e",
                "9.7",
                "--mode",
                mode,
                "-o",
                out.to_str().unwrap(),
                src.to_str().unwrap(),
            ],
        );
        insta::assert_json_snapshot!(name, doc);
    }
}

#[test]
fn json_manifest_with_upscale_gif_and_fit() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Land6, d.path(), "a.mp4");
    copy(Fixture::Gop50Mp4, d.path(), "b.mp4");
    let m = d.path().join("jobs.json");
    std::fs::write(
        &m,
        r#"{"version":1,"videos":[
  {"input":"a.mp4","clips":[
    {"start":"0:01","end":"0:03","name":"plain"},
    {"start":1,"duration":2,"options":{"upscale":{"preset":"reddit-916"}}},
    {"start":"2s","end":"4.5","options":{"gif":{"target":"reddit-comment"}}},
    {"start":0.5,"end":"00:00:05,000","options":{"fit":{"target":"reddit-video"}}}
  ]},
  {"input":"b.mp4","options":{"mode":"accurate"},"clips":[{"start":"00:00:10.50","end":"end"}]}
]}"#,
    )
    .unwrap();
    let doc = plan(d.path(), &["batch", m.to_str().unwrap()]);
    insta::assert_json_snapshot!("json_manifest_with_upscale_gif_and_fit", doc);
}

#[test]
fn csv_manifest_with_upscale_gif_and_fit() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Land6, d.path(), "a.mp4");
    let m = d.path().join("jobs.csv");
    std::fs::write(
        &m,
        "input,start,end,duration,name,mode,upscale_preset,gif_target,fit\n\
         a.mp4,0:01,0:03,,plain,accurate,,,\n\
         a.mp4,1,,2,up,,reddit-916,,\n\
         a.mp4,2s,4.5,,gif,,,reddit-comment,\n\
         a.mp4,0.5,\"00:00:05,000\",,fit,,,,reddit-video\n",
    )
    .unwrap();
    let doc = plan(d.path(), &["batch", m.to_str().unwrap()]);
    insta::assert_json_snapshot!("csv_manifest_with_upscale_gif_and_fit", doc);
}

#[test]
fn whole_video_upscale_and_gif() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Land6, d.path(), "a.mp4");
    let doc = plan(d.path(), &["upscale", "--preset", "reddit-916", src.to_str().unwrap()]);
    insta::assert_json_snapshot!("whole_video_upscale", doc);
    let doc = plan(d.path(), &["gif", "--no-sample", src.to_str().unwrap()]);
    insta::assert_json_snapshot!("whole_video_gif", doc);
}
