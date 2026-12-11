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
