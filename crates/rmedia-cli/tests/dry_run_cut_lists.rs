//! T053 (006, US5): the dry run of every cut source, as text and JSON, pinned by snapshots:
//! chapters, timecode and frame numbers, an EDL with a dissolve and skipped events, YouTube
//! chapter text and a LosslessCut CSV. Each dry run creates no files (FR-017, FR-018).

use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::cargo::cargo_bin;
use rmedia_testkit::{Fixture, fixture, require_ffmpeg};
use serde_json::Value;

/// Keys whose values vary between runs or machines.
const VOLATILE: &[&str] = &["run_id", "eta_ms", "speed", "elapsed_ms", "out_time", "seconds", "speed_x"];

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
                    Some(j) => *s = format!("{}.rmedia~[RUN]{}", &s[..i], &rest[j..]),
                    None => break,
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| redact(x, dir)),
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

/// The dry run's text and redacted JSON for `args` (run in `dir`); checks nothing was written.
fn dry_run(dir: &Path, args: &[&str]) -> (String, Value) {
    let before = files(dir);
    let o = rmedia(dir).arg("clip").args(args).arg("--dry-run").output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    let d = dir.to_string_lossy();
    let mut text = String::from_utf8_lossy(&o.stdout).replace(d.as_ref(), "[DIR]");
    if cfg!(windows) {
        text = text.replace('\\', "/");
    }
    let o = rmedia(dir).arg("clip").args(args).args(["--dry-run", "--json"]).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    let mut v: Value = serde_json::from_slice(&o.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&o.stdout)));
    redact(&mut v, &d);
    assert_eq!(files(dir), before, "a dry run creates no files");
    (text, v)
}

/// Every file under `dir`, but rmedia's own state folders.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if ["state", "config", "cache"].iter().any(|s| p == dir.join(s)) {
                continue;
            }
            if p.is_dir() {
                stack.push(p.clone());
            }
            out.push(p);
        }
    }
    out.sort();
    out
}

fn snap(name: &str, (text, json): (String, Value)) {
    insta::assert_snapshot!(format!("{name}_text"), text);
    insta::assert_json_snapshot!(format!("{name}_json"), json);
}

#[test]
fn chapters() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    snap("chapters", dry_run(d.path(), &["ch.mkv", "--chapters", "--chapters-select", "1-3", "-o", "out"]));
}

#[test]
fn timecode_and_frames() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Tc25Ndf, d.path(), "a.mkv");
    snap(
        "timecode",
        dry_run(
            d.path(),
            &["a.mkv", "-s", "01:00:01:12", "-e", "01:00:02:00", "-o", "out", "--mode", "accurate"],
        ),
    );
    snap(
        "frames",
        dry_run(d.path(), &["a.mkv", "-s", "50f", "-d", "+25f", "-o", "out", "--mode", "accurate"]),
    );
}

/// The OTIO dissolve sample (start timecode 01:00:00:00), with an audio-only event and the
/// outgoing side of the dissolve skipped.
#[test]
fn edl_with_a_dissolve_and_skips() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Tc25Ndf, d.path(), "a.mkv");
    std::fs::write(
        d.path().join("cuts.edl"),
        "TITLE: dissolve test\nFCM: NON-DROP FRAME\n\
         001  AX V C 01:00:01:00 01:00:02:00 01:00:00:00 01:00:01:00\n* FROM CLIP NAME: a.mkv\n\
         002  AX V C 01:00:03:00 01:00:03:00 01:00:01:00 01:00:01:00\n\
         002  AX V D 010 01:00:05:05 01:00:06:00 01:00:01:00 01:00:02:00\n* FROM CLIP NAME: a.mkv\n* TO CLIP NAME: a.mkv\n\
         003  AX A C 01:00:07:00 01:00:08:00 01:00:02:00 01:00:03:00\n",
    )
    .unwrap();
    snap("edl", dry_run(d.path(), &["a.mkv", "--list", "cuts.edl", "-o", "out", "--mode", "accurate"]));
}

#[test]
fn youtube_chapter_text() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Gop50Mp4, d.path(), "talk.mp4");
    std::fs::write(d.path().join("chapters.txt"), "0:00 Intro\n0:20 Setup – the rig\n0:25 Q&A\n").unwrap();
    snap(
        "youtube",
        dry_run(d.path(), &["talk.mp4", "--list", "chapters.txt", "--list-kind", "youtube", "-o", "out"]),
    );
}

#[test]
fn losslesscut_csv() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Gop50Mp4, d.path(), "talk.mp4");
    std::fs::write(
        d.path().join("segments.csv"),
        "Start,End,Name,Tags\n1.5,4,\"Hello, world\",x\n10,,tail,\n",
    )
    .unwrap();
    snap("losslesscut", dry_run(d.path(), &["talk.mp4", "--list", "segments.csv", "-o", "out"]));
}
