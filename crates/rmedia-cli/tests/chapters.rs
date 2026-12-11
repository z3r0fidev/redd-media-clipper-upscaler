//! T014 (006, US1): `rmedia clip --chapters` from the command line.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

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

fn outputs(v: &Value) -> Vec<String> {
    v["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| Path::new(j["output"].as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_dry_run_lists_every_chapter_with_its_origin() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    let o = run(d.path(), &[src.to_str().unwrap(), "--chapters", "--dry-run"]);
    assert!(o.status.success(), "{o:?}");
    let t = text(&o);
    for n in 1..=5 {
        assert!(t.contains(&format!("chapter {n} \"")), "chapter {n}:\n{t}");
    }
    assert!(t.contains("plan: 5 clips from ch.mkv (chapters)"), "{t}");
    assert!(!t.contains('\u{1b}'), "the escape in a title isn't printed:\n{t:?}");

    let o = run(d.path(), &[src.to_str().unwrap(), "--chapters", "--dry-run", "--json"]);
    let v = json(&o);
    let jobs = v["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 5);
    assert!(jobs.iter().all(|j| j["origin"]["kind"] == "chapter"), "{v}");
    assert_eq!(v["cut_lists"][0]["kind"], "chapters");
    assert_eq!(v["cut_lists"][0]["clips"], 5);
    let names = outputs(&v);
    let unique: std::collections::HashSet<_> = names.iter().collect();
    assert_eq!(unique.len(), 5, "{names:?}");
}

#[test]
fn selection_by_number_and_title() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    let v = json(&run(d.path(), &[src.to_str().unwrap(), "--chapters-select", "2,4", "--dry-run", "--json"]));
    let names = outputs(&v);
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[0].contains("_002_") && names[1].contains("_004_"), "{names:?}");
    let v =
        json(&run(d.path(), &[src.to_str().unwrap(), "--chapters-title", "outro", "--dry-run", "--json"]));
    assert_eq!(outputs(&v).len(), 1);
}

#[test]
fn the_flag_may_come_before_the_input() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    let o = run(d.path(), &["--chapters", src.to_str().unwrap(), "--dry-run", "--json"]);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(outputs(&json(&o)).len(), 5);
}

#[test]
fn no_chapters_is_exit_5_and_writes_nothing() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Land6, d.path(), "plain.mp4");
    for json_mode in [false, true] {
        let mut args = vec![src.to_str().unwrap(), "--chapters", "-o", "out"];
        if json_mode {
            args.push("--json");
        }
        let o = run(d.path(), &args);
        assert_eq!(o.status.code(), Some(5), "{o:?}");
        assert!(
            !d.path().join("out").exists()
                || std::fs::read_dir(d.path().join("out")).unwrap().next().is_none()
        );
        if json_mode {
            let v = json(&o);
            assert!(v["issues"].as_array().unwrap().iter().any(|i| i["code"] == "NO_CHAPTERS"), "{v}");
        }
    }
}

#[test]
fn usage_errors_are_exit_2() {
    let d = tempfile::tempdir().unwrap();
    let list = d.path().join("l.txt");
    std::fs::write(&list, "0 1\n").unwrap();
    for args in [
        vec!["a.mkv", "--chapters", "--list", list.to_str().unwrap()],
        vec!["a.mkv", "--chapters", "-s", "1"],
        vec!["a.mkv", "--chapters-select", "2", "-e", "3"],
        vec!["a.mkv", "--chapters-select", "0"],
    ] {
        let o = run(d.path(), &args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {o:?}");
    }
}

#[test]
fn a_folder_with_and_without_chapters_cuts_the_rest() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("in");
    std::fs::create_dir(&f).unwrap();
    copy(Fixture::Chapters5Mkv, &f, "ch.mkv");
    copy(Fixture::Land6, &f, "plain.mp4");
    let o = run(d.path(), &[f.to_str().unwrap(), "--chapters", "--dry-run", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v = json(&o);
    assert_eq!(outputs(&v).len(), 5);
    let warned: Vec<_> =
        v["issues"].as_array().unwrap().iter().filter(|i| i["code"] == "NO_CHAPTERS").collect();
    assert_eq!(warned.len(), 1, "{v}");
    assert_eq!(warned[0]["severity"], "warning");
}

/// SC-003: 20 chapters plan in under 5 s.
#[test]
fn twenty_chapters_plan_quickly() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Chapters20Mkv, d.path(), "ch20.mkv");
    let t = Instant::now();
    let o = run(d.path(), &[src.to_str().unwrap(), "--chapters", "--dry-run", "--json"]);
    let took = t.elapsed();
    assert!(o.status.success(), "{o:?}");
    assert_eq!(outputs(&json(&o)).len(), 20);
    eprintln!("SC-003: 20-chapter dry run took {took:?}");
    assert!(took.as_secs_f64() < 5.0, "{took:?}");
}

/// Review 006 M1/M4: JSON origins carry the safe title, and `cut_lists[]` has the contract's shape.
#[test]
fn json_titles_are_safe_and_cut_lists_list_unselected_chapters() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    let o = run(
        d.path(),
        &[
            src.to_str().unwrap(),
            "--chapters-select",
            "3",
            "--chapters-title",
            "OUTRO",
            "--dry-run",
            "--json",
        ],
    );
    let raw = text(&o);
    assert!(!raw.contains("\\u001b"), "no escape in the JSON: {raw}");
    let v = json(&o);
    assert_eq!(outputs(&v).len(), 2, "a union of number and title");
    assert_eq!(v["jobs"][0]["origin"]["title"], "Émoji 🎬");
    let c = &v["cut_lists"][0];
    assert_eq!(
        (c["kind"].as_str(), c["clips"].as_u64(), c["vfr"].as_bool()),
        (Some("chapters"), Some(2), Some(false))
    );
    let codes: Vec<_> =
        c["skipped"].as_array().unwrap().iter().map(|s| s["code"].as_str().unwrap()).collect();
    assert_eq!(codes, ["NOT_SELECTED"; 3]);

    // Unselected chapters are listed in the text only with --verbose.
    let quiet = text(&run(d.path(), &[src.to_str().unwrap(), "--chapters-select", "3", "--dry-run"]));
    assert!(!quiet.contains("NOT_SELECTED"), "{quiet}");
    let o = rmedia(d.path())
        .args(["-v", "clip", src.to_str().unwrap(), "--chapters-select", "3", "--dry-run"])
        .output()
        .unwrap();
    assert!(text(&o).contains("skipped: chapter 1 \"Intro = café\": NOT_SELECTED"), "{}", text(&o));
}

/// A bad selection on one source and no chapters on another: exit 3, not 5.
#[test]
fn mixed_errors_are_invalid_input() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let ch = copy(Fixture::Chapters5Mkv, d.path(), "ch.mkv");
    let plain = copy(Fixture::Land6, d.path(), "plain.mp4");
    let o = run(
        d.path(),
        &[ch.to_str().unwrap(), plain.to_str().unwrap(), "--chapters-select", "9", "--dry-run"],
    );
    assert_eq!(o.status.code(), Some(3), "{o:?}");
}

/// Review 006 M2: a video whose selected chapters are all empty is as good as none (exit 5).
#[test]
fn only_empty_chapters_is_exit_5() {
    require_ffmpeg!();
    let d = tempfile::tempdir().unwrap();
    let src = copy(Fixture::ChapterZeroLen, d.path(), "z.mkv");
    let o = run(d.path(), &[src.to_str().unwrap(), "--chapters-select", "2", "--dry-run"]);
    assert_eq!(o.status.code(), Some(5), "{o:?}");
}

#[test]
fn an_empty_title_is_a_usage_error() {
    let d = tempfile::tempdir().unwrap();
    let o = run(d.path(), &["a.mkv", "--chapters-title", " "]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
}
