//! T054/T057 (006, US5): `rmedia batch` with manifests whose videos are cut by chapters or a
//! cut list (contracts/manifest.md).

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

fn batch(dir: &Path, args: &[&str]) -> Output {
    rmedia(dir).arg("batch").args(args).output().unwrap()
}

fn json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!("{e}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
    })
}

/// Each job's output file name, start and end.
fn jobs(v: &Value) -> Vec<(String, f64, f64)> {
    v["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| {
            (
                Path::new(j["output"].as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned(),
                j["requested"]["start"].as_f64().unwrap(),
                j["requested"]["end"].as_f64().unwrap(),
            )
        })
        .collect()
}

const YOUTUBE: &str = "0:00 Intro\n0:02 Middle\n0:04 End\n";

#[test]
fn batch_runs_chapters_and_cut_list_sources() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    copy(Fixture::Land6, d.path(), "land.mp4");
    std::fs::create_dir(d.path().join("lists")).unwrap();
    std::fs::write(d.path().join("lists/yt.txt"), YOUTUBE).unwrap();
    std::fs::write(
        d.path().join("m.json"),
        r#"{"version":1,"defaults":{"output_dir":"out"},"videos":[
            {"input":"ch.mkv","chapters":{"numbers":"1-2,5"}},
            {"input":"land.mp4","cut_list":{"path":"lists/yt.txt","kind":"youtube"}}]}"#,
    )
    .unwrap();
    std::fs::write(
        d.path().join("m.csv"),
        "input,start,end,duration,name,output,chapters,cut_list,cut_list_kind,edl_source\n\
         ch.mkv,,,,,out,\"1-2,5\",,,\n\
         land.mp4,,,,,out,,lists/yt.txt,youtube,\n",
    )
    .unwrap();

    let o = batch(d.path(), &["m.json", "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    let plan = json(&o);
    let planned = jobs(&plan);
    assert_eq!(planned.len(), 6, "three chapters and three YouTube chapters: {planned:?}");
    assert_eq!(plan["cut_lists"].as_array().unwrap().len(), 2, "{plan}");
    assert_eq!(plan["cut_lists"][1]["kind"], "youtube");
    assert!(!d.path().join("out").exists(), "a dry run writes nothing");
    // The CSV form plans the same clips.
    let csv = json(&batch(d.path(), &["m.csv", "--dry-run", "--json"]));
    assert_eq!(jobs(&csv), planned);

    let o = batch(d.path(), &["m.json", "--json"]);
    assert!(o.status.success(), "{o:?}");
    let mut written: Vec<String> = std::fs::read_dir(d.path().join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    written.sort();
    let mut expected: Vec<String> = planned.iter().map(|(n, ..)| n.clone()).collect();
    expected.sort();
    assert_eq!(written, expected);
}

/// Moved from T014: a manifest whose `chapters` videos have no chapters exits 5 and writes
/// nothing; with another video that has some, the rest is cut.
#[test]
fn chapters_without_chapters_exit_5() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    copy(Fixture::Land6, d.path(), "plain.mp4");
    copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    std::fs::write(
        d.path().join("none.json"),
        r#"{"version":1,"defaults":{"output_dir":"out"},"videos":[{"input":"plain.mp4","chapters":"all"}]}"#,
    )
    .unwrap();
    let o = batch(d.path(), &["none.json", "--json"]);
    assert_eq!(o.status.code(), Some(5), "{o:?}");
    let v = json(&o);
    assert!(v["issues"].as_array().unwrap().iter().any(|i| i["code"] == "NO_CHAPTERS"), "{v}");
    assert!(!d.path().join("out").exists());

    std::fs::write(
        d.path().join("some.json"),
        r#"{"version":1,"videos":[{"input":"plain.mp4","chapters":"all"},{"input":"ch.mkv","chapters":"all"}]}"#,
    )
    .unwrap();
    let o = batch(d.path(), &["some.json", "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(jobs(&json(&o)).len(), 5);
}

/// A manifest's errors, including ones inside its cut list, are invalid input (exit 3) with their
/// places.
#[test]
fn manifest_cut_list_errors() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("bad.txt"), "0:00 Intro\n0:30 Middle\nnot a chapter\n").unwrap();
    std::fs::write(
        d.path().join("m.json"),
        r#"{"version":1,"videos":[{"input":"a.mp4","cut_list":{"path":"bad.txt","kind":"youtube"}},
                                   {"input":"b.mp4","chapters":"all","clips":[{"start":0,"end":1}]}]}"#,
    )
    .unwrap();
    let o = batch(d.path(), &["m.json", "--dry-run"]);
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("bad.txt:3"), "{err}");
    assert!(err.contains("videos[1]") && err.contains("only one of clips, chapters or cut_list"), "{err}");
}
