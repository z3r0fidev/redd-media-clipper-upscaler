# Validation: 006 Cut Lists

Results of the checks named in `tasks.md` and `quickstart.md`, with dates, counts and run IDs.

## Baseline before 006 (T001, 2026-12-10)

`main` at `d00c85f` (0.5.0 plus the serde lockfile fix `68bfa69`), bundled engine
(`binaries/rmedia-ff*-x86_64-unknown-linux-gnu`, FFmpeg n9.0.2), `RMEDIA_REQUIRE_FFMPEG=1`.

| Check | Command | Result |
|---|---|---|
| Format | `cargo fmt --all --check` | clean |
| Lints | `cargo clippy --workspace -- -D warnings` | clean |
| Workspace tests | `cargo test --workspace` | 642 passed, 0 failed, 17 ignored (67 test binaries) |
| Desktop Rust tests | `cargo test` in `apps/desktop/src-tauri` | 35 passed (11 unit, 20 `bridge.rs`, 4 `media_server.rs`) |
| Desktop UI tests | `npm test` in `apps/desktop` | 55 passed in 9 files |
| Desktop build check | `cargo check` in `apps/desktop/src-tauri` | clean |
| Windows type-check | `RUSTFLAGS="-D warnings" cargo check --workspace --all-targets --target x86_64-pc-windows-gnu --exclude rmedia-sr` | clean |
| Advisories | `cargo deny check advisories` (workspace and desktop) | ok |
| CI on `main` | push of `d00c85f` | run 48711579383: every check passed except "Third-party notices are up to date" (the lockfile's serde bump); fixed in `058719c`, not yet pushed |

Insta snapshots before 006 (20), which must stay unchanged except where a task says otherwise:

- `cli-tests`: `contract_clip_json__clip_dry_run_job_document`, `__clip_run_outcome_events`,
  `__clip_smart_outcome_events`, `__smart_plan_json`. The dry-run job document gains `origin`
  in T010.
- `core-tests` `gif_argv`: `encode`, `palette`.
- `core-tests` `snapshots_ffargs`: `mkv_fast_copies_everything`,
  `mkv_to_mp4_accurate_second_audio_converts_subs`, `mkv_to_ts_drops_subtitles_with_warning`,
  `mp4_accurate_single_seek`, `mp4_fast_two_stage_keyframe_cut`,
  `smart_keeps_colour_sar_and_rotation`, `smart_mp4_parts_and_join`,
  `smart_ts_source_cuts_parts_with_trim`, `ts_accurate_copyts_trim`,
  `video_only_accurate_has_no_audio_codec`, `webm_accurate_vp9_opus`.
- `core-tests` `snapshots_fit_args`: `fit_budget_pass1`, `fit_budget_pass2`, `fit_quality_pass`.

## During 006

- 2026-12-11, full run at T011 (`65344d8`): workspace 695 passed, 0 failed, 17 ignored. Desktop
  19 of 20 passed: `bridge.rs` `a_chosen_ffmpeg_must_identify_itself` failed with "Text file
  busy" (it writes a stub `ffmpeg` script and runs it at once while other tests spawn
  processes). It passes alone. Like the bridge cancel-timing test (fails its 2.5 s limit under
  full parallel load, passes alone in 13 s), it is a load-related failure that predates 006.
- 2026-12-11, US1: SC-003, a 20-chapter dry run (`Chapters20Mkv`, debug build), took 0.62 s
  (target under 5 s).
- 2026-12-11, US2: SC-001's frame matrix (`cutlist_frames.rs`), first and last frame of every
  output decoded from the frame bars: **64 of 64 exact** (8 rates: 23.976, 24, 25, 29.97, 30, 50,
  59.94, 60; MKV and MP4; accurate and smart; timecode and `Nf`; clip `[2 s + 3 frames, 4 s + 7
  frames)`), with no half-frame bias. Fast mode starts on the keyframe before (frame 50 for 53).
  SC-002: the 24-hour drop-frame table round-trips at 29.97 and 59.94 (`drop_frame_24h_table`).
- 2026-12-11, US5 (T060): `dry_run_cut_lists.rs` (12 snapshots, text and JSON for chapters,
  timecode, frames, EDL, YouTube and LosslessCut; no files created), `manifest_cuts.rs` (JSON and
  CSV manifests with `chapters` and `cut_list` plan the same jobs, run them, exit 5/3),
  `cutlist_us5.rs` (expanded clips plan as the lists do, SC-006), the bridge tests (imports plan
  as the CLI does; EDL source chooser; manifest cut lists guarded; time fields resolve) and the
  UI's vitest (`cutlist.test.ts`, `cutlist.svelte.test.ts`: 12 new, 67 in all) pass.

### Manual check (T060), private Xvfb display :99, never the real display

Debug build (`tauri build --debug --no-bundle`), isolated XDG and `RMEDIA_*` folders, the bundled
FFmpeg. Sources: copies of the testkit's `Chapters5Mkv` (`talk.mkv`), `Tc25Ndf` (`a.mkv`, 25 fps,
starting at 01:00:00:00) and `Gop50Mp4` (`b.mp4`). Input driven with XTest; the GTK chooser's
path pasted from the clipboard (typed paths are mangled by its completion).

| Step | Result |
|---|---|
| Sources › **Cut by chapters…** on `talk.mkv` | Five chapters listed, all ticked, with titles (`Intro = café`, `日本語 / slash: "q"`, `Émoji 🎬`, `a/b:c*?`, `Outro`) and times; untick 4 → **Add 4 clips** → "Imported 4 clips from the chapters of talk.mkv"; each row labelled `chapter N "title"` |
| Queue › **Import cut list…**, kind Auto, `cuts.edl` (a cut, a 10-frame dissolve, an audio-only event) on `a.mkv` | "Imported 2 clips from cuts.edl (2 skipped)": event 001 at 00:00:01.000–00:00:02.000 (record timecode minus 01:00:00:00); event 002 at 00:00:05.200–00:00:06.000 with a `dissolve 10` badge |
| Start field `01:00:01:12` | Kept as written; "00:00:01.480 · frame 37" under it |
| End field `+25f` | Kept as written; "+00:01.000" under it; length 1.0 s |
| ↓ on event 001 | Rows swap; labels and badge move with them |
| Start field `00:00:02:30` on talk.mkv | Field in red: "frame 30 doesn't exist at 25 frames per second (00 to 24)"; the row keeps 2 s |
| **Run 6 jobs** | "Finished · 6 succeeded": `talk_001_Intro = café.mkv` … `talk_004_Outro.mkv`, `a_001_a.mkv`, `a_002_a.mkv` (fast mode, keyframe-snapped) |

Known limitation: once chapters become queue rows, `{index}` is the row's position, so chapter 5
above is written as `talk_004_Outro` where the CLI writes `talk_005_Outro`. Names match whenever
the selection is contiguous from chapter 1.

## Phase 8 (T062–T063, 2026-12-11)

### Quickstart end to end on Linux (T063)

Fixtures made with the bundled ffmpeg as quickstart.md says (`ch.mkv`: five 2 s chapters, one
titled `a/b:c*?`; `tc2997.mp4`: 29.97 fps, start `01:00:00;00`; `plain.mp4`: 25 fps, 60 s).

| Scenario | Result |
|---|---|
| SC-003 `clip ch.mkv --chapters --dry-run` | 5 clips, `ch_001_Intro` … `ch_005_Outro`, `a/b:c*?` → `ch_002_a_b_c__`; JSON origins `[1,2,3,4,5]`; 0.26 s |
| `--chapters-select 2,4` / `--chapters-title outro` | `_002_`, `_004_` / `_005_Outro` written |
| `--chapters` on `plain.mp4` | exit 5, nothing written |
| `--chapters --mode accurate` | each clip 50 frames (2 s at 25 fps), matching its chapter exactly |
| SC-001 `-s 00:00:10:12 -e 00:00:20:00` vs `-s 262f -e 500f`, accurate | 238 frames each, identical frame by frame (framemd5); first frame is source frame 262 and last 499 (PSNR 49.0 / 47.0 dB against ≤ 24.4 dB for the neighbours) |
| `tc2997.mp4 -s '01:01:00;02' -d 300f` | frame 1800 → 2100, 00:01:00.060 → 00:01:10.070 |
| `'01:01:00;00'` at 29.97 / `'00:00:10;00'` at 25 fps | refused, exit 3, with the reason |
| `00:01:30.50` | still read as 90.5 s (past this 60 s video: refused as before); `00:00:30.50` → 30.5 s |
| Story 3 EDL | 2 clips, event 002 `dissolve 10`; event 002 outgoing and 003 audio-only skipped with codes; the DF copy on 25 fps refused (exit 3) |
| Story 4 YouTube | 0–20, 20–45, 45–60; the same file without `--list-kind youtube` is refused (exit 3) |
| Story 4 LosslessCut | auto-detected; `a, "b"` 1.5–4 s and `Last` 50 s–end |
| Manifest with `chapters`, `cut_list` and DF timecode clips | 5 jobs; `01:00:10;00` + `30f` → 10.010–11.011 s |

Automated (SC-002, SC-004, SC-005, SC-006): full workspace and desktop suites 858 passed, 0
failed; vitest 71 passed; fmt and clippy (`-D warnings`, workspace and desktop) clean; MinGW
`x86_64-pc-windows-gnu` workspace check clean. Windows itself runs through CI (run 48852713440
on `c832e6b`: every job green, `test (windows-latest, bundled engine)` included).

Found while writing the docs and fixed: P8-1 (a manifest's cut list judged by its canonical
path, so a link named `cuts.txt` can't read another file) and P8-2; P8-3 goes to T064
(`progress.md`).

## SC-007 Kit and Release Dry Run (2026-12-12)

A `release.yml` dispatch on `main` (`37b5ed6`, run 49003251022) built the packages for the owner
check:

- Both package jobs passed. The CLI reports `rmedia 0.6.0`, and the installers are named
  `rmedia_0.6.0_*`.
- The `checksums` job failed: it found 8 release files instead of 6. Tauri 2.13's bundler keeps
  two `linuxdeploy` AppImages in `bundle/appimage/tools/`, and the upload pattern picked them
  up. Fixed in `1701cc8`: the upload now leaves that folder out. Confirmed 2026-12-15 by a
  second dispatch (`f8d6b8f`, run 49583264766): every job passed, and `checksums` found exactly
  the 6 release files and wrote `SHA256SUMS`, the SBOM and the attestation. That run's packages
  are a check only; the tag build makes the release files.
- Because that job failed, the run has no `SHA256SUMS` and no attestation. The owner kit
  records the downloaded files' sha256 values instead:

| File | sha256 |
|---|---|
| `rmedia-cli-main-x86_64-unknown-linux-gnu.tar.gz` | `4c0f56c81b3e896b90933d7e53d769c4ae58fea221199f46a4bc76481de0ebeb` |
| `rmedia-cli-main-x86_64-pc-windows-msvc.zip` | `7e81bc142602dc75e14a5ce8adbcacac87026fe48cff586e845070ec53ce6a84` |
| `rmedia_0.6.0_x64_en-US.msi` | `3b18aa54856fcfb681e55cc23f7a86aa3579f27699fa16fa727b0a302f75f035` |
| `rmedia_0.6.0_x64-setup.exe` | `becc95b04b6173918834f68c71c676fb5bd072f6ae8ced861e5db23743b101bf` |
| `rmedia_0.6.0_amd64.deb` | `9e5b6426d8fa82b07118ada52fd41418ea6d78be0f44397935c8ea7d7db6f7ce` |
| `rmedia_0.6.0_amd64.AppImage` | `ee76cbb6872b9adffbe450de03290b3f1e4565d469ec0394ce4574646c543109` |

The packaged CLI and `rmedia-ffmpeg` made the runbook's part 2 test videos (`tc-ndf.mov`, 25
fps from `01:00:00:00`; `tc-df.mov`, 29.97 DF from `01:00:00;00`; 2 minutes each). Their dry runs
resolve `01:01:00;02` → frame 1800 and `01:00:21:13` → frame 538. SC-007 itself (parts 3–5)
is open.
