//! T027 (006, US2): timecode and frame numbers on the command line and in clip lists.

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

#[test]
fn timecode_resolves_with_written_text_and_frames() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Gop50Mp4, d.path(), "g.mp4");
    let o = run(
        d.path(),
        &[src.to_str().unwrap(), "-s", "00:00:10:12", "-e", "00:00:20:00", "--dry-run", "--json"],
    );
    assert!(o.status.success(), "{o:?}");
    let j = &json(&o)["jobs"][0];
    assert_eq!(j["written"]["start"], "00:00:10:12");
    assert_eq!(j["written"]["end"], "00:00:20:00");
    assert_eq!((j["frames"]["start"].as_u64(), j["frames"]["end"].as_u64()), (Some(262), Some(500)));
    assert_eq!(j["requested"]["start"].as_f64(), Some(10.48));
}

#[test]
fn drop_frame_at_25_fps_is_exit_3() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Gop50Mp4, d.path(), "g.mp4");
    let o = run(d.path(), &[src.to_str().unwrap(), "-s", "00:00:10;00", "--dry-run"]);
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("29.97"), "{o:?}");
}

#[test]
fn clock_times_keep_their_meaning() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Gop50Mp4, d.path(), "g.mp4");
    let v =
        json(&run(d.path(), &[src.to_str().unwrap(), "-s", "00:00:30.50", "-d", "2", "--dry-run", "--json"]));
    let j = &v["jobs"][0];
    assert_eq!(j["requested"]["start"].as_f64(), Some(30.5));
    assert!(j.get("written").is_none() && j.get("frames").is_none(), "{j}");
}

#[test]
fn a_clip_list_line_in_timecode() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Gop50Mp4, d.path(), "g.mp4");
    let list = d.path().join("cuts.txt");
    std::fs::write(&list, "00:00:01:00 00:00:02:00 tc\n75f +25f frames\n").unwrap();
    let o = run(d.path(), &[src.to_str().unwrap(), "--list", list.to_str().unwrap(), "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    let v = json(&o);
    let spans: Vec<_> = v["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| (j["requested"]["start"].as_f64().unwrap(), j["requested"]["end"].as_f64().unwrap()))
        .collect();
    assert_eq!(spans, [(1.0, 2.0), (3.0, 4.0)]);
}

#[test]
fn a_bad_start_timecode_is_exit_2() {
    let d = tempfile::tempdir().unwrap();
    for bad in ["bogus", "01:00", "25f"] {
        let o = run(d.path(), &["a.mp4", "-s", "1", "--start-timecode", bad]);
        assert_eq!(o.status.code(), Some(2), "{bad}: {o:?}");
    }
}

#[test]
fn start_timecode_none_counts_from_zero() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Tc25Ndf, d.path(), "t.mkv");
    let tag = json(&run(d.path(), &[src.to_str().unwrap(), "-s", "01:00:10:00", "--dry-run", "--json"]));
    let none = json(&run(
        d.path(),
        &[src.to_str().unwrap(), "-s", "00:00:10:00", "--start-timecode", "none", "--dry-run", "--json"],
    ));
    assert_eq!(tag["jobs"][0]["requested"]["start"].as_f64(), Some(10.0));
    assert_eq!(none["jobs"][0]["requested"]["start"].as_f64(), Some(10.0));
}
