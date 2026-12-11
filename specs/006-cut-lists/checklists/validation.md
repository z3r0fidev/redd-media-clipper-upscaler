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
