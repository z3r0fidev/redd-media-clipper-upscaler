//! T046 (006, US4): YouTube chapter text and LosslessCut CSV from the command line.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use assert_cmd::cargo::cargo_bin;
use rmedia_testkit::{Fixture, fixture, require_ffmpeg};
use serde_json::Value;

/// `rmedia` isolated in `dir` (no user presets, GPU, gifsicle or gifski).
fn rmedia(dir: &Path) -> Command {
    let mut c = Command::new(cargo_bin("rmedia"));
    let none = dir.join("no-driver.json");
    c.env("RMEDIA_STATE_DIR", dir.join("state"))
        .env("RMEDIA_CONFIG_DIR", dir.join("config"))
        .env("RMEDIA_CACHE_DIR", dir.join("cache"))
        .env("VK_DRIVER_FILES", &none)
        .env("VK_ICD_FILENAMES", &none)
        .env("RMEDIA_GIFSICLE", dir.join("no-gifsicle"))
        .env("RMEDIA_GIFSKI", dir.join("no-gifski"))
        .current_dir(dir);
    c
}

fn copy(kind: Fixture, dir: &Path, name: &str) -> PathBuf {
    let dst = dir.join(name);
    std::fs::copy(fixture(kind), &dst).unwrap();
    dst
}

fn run(dir: &Path, args: &[&str]) -> Output {
    rmedia(dir).arg("clip").args(args).output().unwrap()
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(o)))
}

fn setup(d: &Path) -> PathBuf {
    copy(Fixture::Gop50Mp4, d, "a.mp4")
}

fn write(d: &Path, name: &str, body: &str) -> PathBuf {
    let p = d.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn jobs(o: &Output) -> Vec<Value> {
    json(o)["jobs"].as_array().cloned().unwrap_or_default()
}

/// Story 4 scenario 1, as `--list-kind youtube`; without it the text is a clip list (FR-011).
#[test]
fn youtube_text_needs_its_kind() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = setup(d.path());
    let yt = write(d.path(), "yt.txt", "0:00 Intro\n0:15 Setup\n0:40 Result\n");
    let s = src.to_str().unwrap();
    let o =
        run(d.path(), &[s, "--list", yt.to_str().unwrap(), "--list-kind", "youtube", "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    let j = jobs(&o);
    let names: Vec<_> =
        j.iter().map(|j| j["output"].as_str().unwrap().rsplit('/').next().unwrap().to_owned()).collect();
    assert_eq!(j.len(), 3, "{names:?}");
    assert!(names[0].contains("Intro") && names[2].contains("Result"), "{names:?}");
    assert_eq!(json(&o)["cut_lists"][0]["kind"], "youtube");
    let auto = run(d.path(), &[s, "--list", yt.to_str().unwrap(), "--dry-run"]);
    assert_eq!(auto.status.code(), Some(3), "{auto:?}");
}

/// The YouTube warnings are shown and the clips still planned.
#[test]
fn youtube_warnings_are_shown() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = setup(d.path());
    let yt = write(d.path(), "yt.txt", "0:05 Late\n0:08 Short\n");
    let o = run(
        d.path(),
        &[src.to_str().unwrap(), "--list", yt.to_str().unwrap(), "--list-kind", "youtube", "--dry-run"],
    );
    assert!(o.status.success(), "{o:?}");
    let all = format!("{}{}", text(&o), String::from_utf8_lossy(&o.stderr));
    assert!(
        all.contains("not 0:00") && all.contains("2 chapter(s)") && all.contains("shorter than"),
        "{all}"
    );
    assert!(all.contains("2 clip(s) planned"), "{all}");
}

/// LosslessCut's header is recognised; the frames kind is named.
#[test]
fn losslesscut_csv_auto_and_frames() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = setup(d.path());
    let s = src.to_str().unwrap();
    let llc = write(d.path(), "llc.csv", "Start,End,Name\n1.5,4,\"Goal, replay\"\n50,,Last\n");
    let o = run(d.path(), &[s, "--list", llc.to_str().unwrap(), "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(json(&o)["cut_lists"][0]["kind"], "losslesscut");
    assert_eq!(jobs(&o).len(), 2);
    let frames = write(d.path(), "frames.csv", "Start,End,Name\n25,75,a\n");
    let o = run(
        d.path(),
        &[s, "--list", frames.to_str().unwrap(), "--list-kind", "losslesscut-frames", "--dry-run", "--json"],
    );
    assert!(o.status.success(), "{o:?}");
    let j = &jobs(&o)[0];
    assert_eq!(
        (j["requested"]["start"].as_f64(), j["requested"]["end"].as_f64()),
        (Some(1.0), Some(3.0)),
        "{j}"
    );
    let bad = write(d.path(), "bad.csv", "Start,End,Name\nabc,2\n1,2,a\"b\n");
    let o = run(d.path(), &[s, "--list", bad.to_str().unwrap(), "--dry-run"]);
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("bad.csv:2") && err.contains("bad.csv:3"), "{err}");
}

#[test]
fn list_kind_and_edl_source_need_the_right_list() {
    let d = tempfile::tempdir().unwrap();
    let o = run(d.path(), &["a.mp4", "--list-kind", "youtube", "--dry-run"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let o = run(
        d.path(),
        &["a.mp4", "--list", "x.txt", "--list-kind", "youtube", "--edl-source", "a", "--dry-run"],
    );
    assert_eq!(o.status.code(), Some(2), "{o:?}");
}

/// Senior review 006 US4 L7: a chapter past the video is an error for its line; a list shared
/// by two inputs shows its warnings and notes once; an end past the video is clamped.
#[test]
fn edges_against_the_video() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let a = setup(d.path());
    let b = copy(Fixture::Gop50Mp4, d.path(), "b.mp4");
    let (a, b) = (a.to_str().unwrap(), b.to_str().unwrap());
    let yt = write(d.path(), "late.txt", "0:00 a\n0:30 b\n1:00 c\n");
    let o = run(d.path(), &[a, "--list", yt.to_str().unwrap(), "--list-kind", "youtube", "--dry-run"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("late.txt:3") && err.contains("at or beyond the end"), "{o:?}");
    let short = write(d.path(), "short.txt", "0:00 a\n0:05 b\n");
    let o = run(
        d.path(),
        &[a, b, "--list", short.to_str().unwrap(), "--list-kind", "youtube", "--dry-run", "--json"],
    );
    assert!(o.status.success(), "{o:?}");
    let issues = json(&o)["issues"].as_array().cloned().unwrap_or_default();
    let warn = |s: &str| issues.iter().filter(|i| i["message"].as_str().unwrap_or("").contains(s)).count();
    assert_eq!((warn("2 chapter(s)"), warn("shorter than")), (1, 1), "{issues:?}");
    let tags = write(d.path(), "tags.csv", "Start,End,Name,tag\n1,90,long,x\n");
    let o = run(d.path(), &[a, b, "--list", tags.to_str().unwrap(), "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    let v = json(&o);
    let notes: usize =
        v["cut_lists"].as_array().unwrap().iter().map(|r| r["notes"].as_array().map_or(0, Vec::len)).sum();
    assert_eq!(notes, 1, "{}", v["cut_lists"]);
    let j = &v["jobs"][0];
    assert_eq!(j["requested"]["end"].as_f64(), Some(60.0), "{j}");
}
