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
| CI on `main` | push of `d00c85f` | run 48711579383 (see below when finished) |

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
