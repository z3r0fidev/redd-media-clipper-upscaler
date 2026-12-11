//! T037 (006, US3): `rmedia clip --list cuts.edl` from the command line.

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

/// The OTIO dissolve sample on the 25 fps fixture (start timecode 01:00:00:00), plus an
/// audio-only event.
const EDL: &str = "TITLE: dissolve test\nFCM: NON-DROP FRAME\n\
001  AX V C 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n* FROM CLIP NAME: a.mkv\n\
002  AX V C 01:00:03:00 01:00:03:00 01:00:01:00 01:00:01:00\n\
002  AX V D 010 01:00:05:05 01:00:06:00 01:00:01:00 01:00:02:00\n* FROM CLIP NAME: a.mkv\n* TO CLIP NAME: a.mkv\n\
003  AX A C 01:00:07:00 01:00:08:00 01:00:02:00 01:00:03:00\n";

fn setup(d: &Path) -> (PathBuf, PathBuf) {
    let src = copy(Fixture::Tc25Ndf, d, "a.mkv");
    let edl = d.join("cuts.edl");
    std::fs::write(&edl, EDL).unwrap();
    (src, edl)
}

#[test]
fn the_dry_run_lists_events_and_skips() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let (src, edl) = setup(d.path());
    let o = run(d.path(), &[src.to_str().unwrap(), "--list", edl.to_str().unwrap(), "--dry-run"]);
    assert!(o.status.success(), "{o:?}");
    let t = text(&o);
    assert!(
        t.contains("plan: 2 clips from a.mkv (cuts.edl, FCM NON-DROP FRAME, start timecode 01:00:00:00)"),
        "{t}"
    );
    assert!(t.contains("event 002  dissolve 10"), "{t}");
    assert!(
        t.contains("event 002: EDL_TRANSITION_OUTGOING") && t.contains("event 003: EDL_AUDIO_ONLY"),
        "{t}"
    );
    assert!(
        t.contains("a_001_a.mkv") && !t.contains(".mkv.mkv"),
        "the clip name loses the file's extension: {t}"
    );
}

#[test]
fn json_carries_origin_transition_and_skips() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let (src, edl) = setup(d.path());
    let v = json(&run(
        d.path(),
        &[src.to_str().unwrap(), "--list", edl.to_str().unwrap(), "--dry-run", "--json"],
    ));
    let jobs = v["jobs"].as_array().unwrap();
    assert!(jobs.iter().all(|j| j["origin"]["kind"] == "edl_event"), "{v}");
    assert_eq!(jobs[1]["transition"], serde_json::json!({"kind": "dissolve", "frames": 10}));
    assert_eq!(jobs[1]["origin"]["event"], 2);
    let codes: Vec<_> =
        v["cut_lists"][0]["skipped"].as_array().unwrap().iter().map(|s| s["code"].clone()).collect();
    assert_eq!(codes, ["EDL_TRANSITION_OUTGOING", "EDL_AUDIO_ONLY"]);
    assert_eq!(v["cut_lists"][0]["fcm"], "non_drop");
}

#[test]
fn edl_source_needs_an_edl_and_list_kind_needs_a_list() {
    let d = tempfile::tempdir().unwrap();
    let list = d.path().join("c.txt");
    std::fs::write(&list, "1 2\n").unwrap();
    // Inputs are checked first; this one only has to exist.
    std::fs::write(d.path().join("a.mp4"), b"").unwrap();
    let o = run(d.path(), &["a.mp4", "--list", list.to_str().unwrap(), "--edl-source", "x", "--dry-run"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let o = run(d.path(), &["a.mp4", "-s", "1", "--list-kind", "edl"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let o = run(d.path(), &["a.mp4", "--list", "x", "--list-kind", "edl", "--list-kind", "clips"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
}

#[test]
fn a_malformed_edl_lists_every_bad_line() {
    let d = tempfile::tempdir().unwrap();
    let edl = d.path().join("bad.edl");
    std::fs::write(
        &edl,
        "001 AX V C 01:00:01:00 01:00:02:00\n002 AX V Q 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n",
    )
    .unwrap();
    let o = run(d.path(), &["a.mp4", "--list", edl.to_str().unwrap(), "--dry-run"]);
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("bad.edl:1") && err.contains("bad.edl:2"), "{err}");
}

#[test]
fn edls_without_the_extension_or_a_header() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let (src, _) = setup(d.path());
    let other = d.path().join("cuts.txt");
    // No TITLE:/FCM: line and no .edl: the first line is an event line, so auto reads an EDL
    // (senior review 006 US3 M5); naming the kind works too.
    std::fs::write(&other, EDL.lines().skip(2).collect::<Vec<_>>().join("\n")).unwrap();
    let auto = run(d.path(), &[src.to_str().unwrap(), "--list", other.to_str().unwrap(), "--dry-run"]);
    assert!(auto.status.success(), "{auto:?}");
    assert!(text(&auto).contains("event 002  dissolve 10"), "{}", text(&auto));
    let named = run(
        d.path(),
        &[src.to_str().unwrap(), "--list", other.to_str().unwrap(), "--list-kind", "edl", "--dry-run"],
    );
    assert!(named.status.success(), "{named:?}");
}

/// FR-016: two inputs, one EDL naming both: each video cuts its own events.
#[test]
fn two_inputs_each_cut_their_own_events() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let a = copy(Fixture::Tc25Ndf, d.path(), "a.mkv");
    let b = copy(Fixture::Tc25Ndf, d.path(), "b.mkv");
    let edl = d.path().join("two.edl");
    std::fs::write(
        &edl,
        "001  AX V C 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n* FROM CLIP NAME: a.mkv\n\
         002  BX V C 01:00:03:00 01:00:04:00 01:00:01:00 01:00:02:00\n* FROM CLIP NAME: b.mkv\n",
    )
    .unwrap();
    let v = json(&run(
        d.path(),
        &[a.to_str().unwrap(), b.to_str().unwrap(), "--list", edl.to_str().unwrap(), "--dry-run", "--json"],
    ));
    let lists = v["cut_lists"].as_array().unwrap();
    let per: Vec<_> =
        lists.iter().map(|c| (c["clips"].as_u64().unwrap(), c["skipped"][0]["code"].clone())).collect();
    assert_eq!(per, [(1, "EDL_OTHER_SOURCE".into()), (1, "EDL_OTHER_SOURCE".into())]);
}
