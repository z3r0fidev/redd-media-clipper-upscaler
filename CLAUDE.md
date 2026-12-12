# rmedia — project guide for agents

Linux + Windows video toolkit: clipping (001), mobile upscaling + smart reframe (002), GIF export
for Reddit (003). Spec-driven via Spec Kit.

## Where things are
- Constitution: `.specify/memory/constitution.md` (read before planning or reviewing).
- Research outlines: `research/` (01 clipping/discovery, 02 upscaling, 03 mobile displays,
  04 stack/packaging, 05 GIF export, 06–09 verified device/upscaler/reframe research for 002,
  10 Reddit post limits as of 2026-11-13). Items marked [K]/[verify]/[unverified] are not yet confirmed.
- Feature specs: `specs/NNN-name/` (spec, plan, research, data-model, contracts, quickstart, tasks).
- Docs: start at `docs/README.md` (user, admin, developer, API, architecture, operations, security, reference).
- Done and released: 001 (`specs/001-video-clipping/`, 0.1.0, tag v0.1.0), 002
  (`specs/002-mobile-upscale/`, 112/112, 0.2.0, tag v0.2.0), **003 GIF export for Reddit**
  (`specs/003-gif-export/`, 80/80, 0.3.0, tag v0.3.0 on b96bfdd; GitHub release v0.3.0 published
  2026-11-15 from tag build run 43573283485, unsigned) and **004 Smart cut** (`specs/004-smart-cut/`,
  59/59, 0.4.0, tag v0.4.0 on 092171f; GitHub release v0.4.0 published 2026-11-18 from tag build run
  44075993817, unsigned, after the owner checks on every platform passed). rmedia is AGPL-3.0-or-later; releases bundle gifski.
  Owner checks left: a comment GIF upload, the 002 two-phone test and +3 VMAF. The 005 video
  upload (SC-008) passed 2026-11-23: `reddit-video` verified (1 GB, 15 min; no video in 18+ or
  private communities). Reddit post GIFs: 100 MB hard limit from the owner's uploads (2026-11-23); `reddit-post`
  is 8 MB soft / 100 MB hard, verified (version 2).
  Pending list and review findings: `docs/roadmap.md`.
- **005 budgeted Reddit video** (released as 0.5.0 on 2026-11-23; specified 2026-11-19: `specs/005-budgeted-reddit-video/spec.md`;
  limits as of 2026-11-13 in `research/10`; planned 2026-11-19: `--fit TARGET`, two-pass x264 with
  a VBV ceiling, measured before commit (research R1); tasks 2026-11-19: T001–T047, MVP = US1 (T001–T022)).
- **006 cut lists** (0.6.0, built, not yet released; specified 2026-12-06, clarified and planned
  2026-12-10, built 2026-12-10/11: `specs/006-cut-lists/`, 65/65): chapters, YouTube chapter text,
  CMX3600 EDL, LosslessCut CSV, SMPTE timecode (`;` only for drop-frame; DF and NDF don't mix with
  the start timecode's kind) and `1234f` frame numbers feeding the existing clip pipeline;
  `--list-kind`, `--chapters`, `--edl-source`, `--start-timecode`; exit 5 = `NO_CHAPTERS`.
  Reviews in `progress.md` (no high open). Version 0.6.0 set; notes `docs/releases/0.6.0.md`. The
  `v0.6.0` tag waits for owner check SC-007 (`docs/operations/cut-lists-owner-checks.md`: real
  Resolve/Premiere EDLs, NDF and DF, and a LosslessCut CSV) and the Windows desktop smoke test.
- Session handoff: `docs/handoff.md` (rewritten at every session close).
- 005 progress: T001–T047 done (47/47) (Phases 1–2, US1, the MVP: `rmedia clip --fit` works, under the cap,
  repeatable (research R13), with retries; US2: length refusals and trims, the size ladder,
  `BUDGET_UNREACHABLE` with `min_cap`, HDR tone-map, fps caps; US3: the dry-run line and JSON
  `fit` block, `clip --list-fit-targets`, `doctor`'s fit block; US4: `upscale --fit`,
  `clip --upscale --fit` on every tier, `fit` in JSON/CSV manifests and `batch --fit`; US5: the desktop target picker with the
  prediction (`fit_plan`), queue and run labels, Settings › Targets, Xvfb check). Every fit
  encode runs on one thread so outputs repeat exactly (R13 revised). Phase 8 done 2026-11-20: docs
  (T044), quickstart end to end (T045), self-review (T046, `progress.md`: two mediums and two lows
  fixed; agent reviews 2026-11-20: two mediums and four lows fixed), release prep (T047: version 0.5.0, `docs/releases/0.5.0.md` draft, owner runbook
  `docs/operations/fit-owner-checks.md`). SC-008 passed 2026-11-23. Released as v0.5.0 on 2026-11-23 (tag on 1171a0f; GitHub release from tag build run 45143644104, unsigned).
- 004 progress: T001–T059 done (59/59) (Phases 1–2, US1, the MVP: `rmedia clip --mode smart` works,
  verified and cancellable, and US2: every risky source falls back with a reason,
  `--no-smart-fallback` makes it an error, and US3: the dry run shows the parts, shares and
  reasons, and US4: smart mode in JSON/CSV manifests and desktop exports, with CLI = desktop
  outputs, and US5: the desktop app's Smart mode, keyframe ticks and head/copy/tail bands; `research.md` R3/R5/R7 record what changed). Security L1 is done too. Phase 8 is done:
  docs, validation and T059's reviews (no high; mediums fixed; `specs/004-smart-cut/progress.md`).
  Released as v0.4.0 on 2026-11-18 (owner checks: `docs/operations/smart-cut-owner-checks-results-*.md`;
  notes: `docs/releases/0.4.0.md`). Lows: roadmap item 27 done; review items 17–21 done 2026-11-19. Run tests with `RMEDIA_FFMPEG`/`RMEDIA_FFPROBE` set to
  `binaries/rmedia-ff*-x86_64-unknown-linux-gnu` (the system ffmpeg lacks libvmaf).
- Session close: follow `docs/operations/session-close.md`.
- The AI worker `crates/rmedia-sr` needs `cargo xtask fetch-ncnn` (and `fetch-models` for its GPU
  tests) before `cargo build --workspace`.
- Git: public remote `origin` (github.com/z3r0fidev/redd-media-clipper-upscaler), work on `main`.
  CI must be green. Pinned third-party downloads are mirrored: after `cargo xtask pin-tools`,
  run the `ffmpeg-source` workflow and `cargo xtask mirror mirror-<date>`; `cargo xtask
  check-pins --online` must pass.

## Stack
- Rust 1.94 workspace: `crates/rmedia-core` (ALL media logic), `crates/rmedia-cli` (bin `rmedia`),
  `crates/rmedia-testkit` (lavfi fixtures), `crates/rmedia-sr` (AI worker over ncnn; `unsafe` in its `ffi.rs`,
  plus three one-function OS exceptions in core listed in `docs/security/security-model.md`), `apps/desktop` (Tauri 2.x + Svelte 5 + TS), `xtask`.
- FFmpeg/ffprobe are subprocesses only (never linked); bundled as `rmedia-ffmpeg`/`rmedia-ffprobe`.

## Rules
- No media logic in CLI or Tauri crates; add it to core and expose it.
- Spawn tools with argv only, paths as `file:<path>`, through `exec::process` (kill-tree aware).
- Never write to a source file; outputs go through `.part` → verify → no-clobber commit.
- Tests first; generate media with `rmedia-testkit`; never commit binary fixtures.
- `cargo fmt`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace` must pass.
- Commits: Conventional Commits.

<!-- SPECKIT START -->
Active plan: specs/006-cut-lists/plan.md
<!-- SPECKIT END -->
