# Session Handoff

Last updated: 2026-12-11. Written at each session close
([Closing a session](operations/session-close.md), step 6); it replaces the previous handoff.

## 1. Goal

Build feature **006 Cut lists** (`specs/006-cut-lists/`, version 0.6.0) task by task: embedded
chapters, YouTube chapter text, CMX3600 EDLs, LosslessCut CSVs, SMPTE timecode and frame numbers,
all feeding the existing clip pipeline. Each story was reviewed by the senior code reviewer and
the security auditor; every high and medium finding was fixed, and lows where cheap. Findings are
in `specs/006-cut-lists/progress.md`.

## 2. Current Status

- **006**: 65 of 65 tasks done (2026-12-11). US1–US5 and Phase 8 (docs, quickstart run, final
  review, release prep) are complete. No high or medium finding is open.
- **Version**: 0.6.0 is set in every manifest. The notes are `docs/releases/0.6.0.md`, renamed from
  `0.6.0-dev.md`. Not tagged.
- **The tag waits for two checks**:
  - owner check SC-007, which has its own runbook (`docs/operations/cut-lists-owner-checks.md`);
  - the Windows desktop smoke test for the Tauri 2.13 and `process-wrap` 11 changes.
- **CI on `main`**:
  - green on `386f0bc` (US5, run 48881743679, every job including the Windows tests and the
    desktop build);
  - `da8c7ec` (Phase 8 docs and review fixes) was running at the time of writing (run 48925088435);
  - the T065 release-prep commit comes after it.
- **Local checks** before the Phase 8 commit:
  - 863 workspace tests passed, 0 failed;
  - vitest 71 passed, and svelte-check is clean;
  - fmt and workspace clippy pass, and desktop clippy is clean;
  - the MinGW Windows check passes.
- **Dependabot**: PRs #53, #54, #56, #57 and #58 are open. #52 and #55 were replaced by #57 and #58.

## 3. Files Involved

| File | Role |
|---|---|
| `specs/006-cut-lists/tasks.md`, `progress.md`, `checklists/validation.md` | Tasks (65/65), review findings per story, quickstart results |
| `crates/rmedia-core/src/cutlist/` | `timebase`, `chapters`, `youtube`, `edl`, `losslesscut` parsers and resolution |
| `crates/rmedia-core/src/plan/cutsource.rs` | Turns a chapter list or cut list into clip jobs, with origins and skip reports |
| `crates/rmedia-core/src/input/` | Manifests: `chapters`, `cut_list`, `start_timecode`; the cut-list path policy |
| `crates/rmedia-cli/` | `--chapters`, `--list-kind`, `--edl-source`, `--start-timecode`, exit 5 |
| `apps/desktop/src-tauri/src/ops/cutlist.rs`, `allowed.rs`, `queue.rs` | `resolve_time`, `chapters`, `load_cut_list`, `cut_by_chapters`; canonical-path and UNC rules |
| `apps/desktop/src/` | **Cut by chapters…**, **Import cut list…**, time fields with the resolved label, badges, ↑/↓ |
| `docs/api/*`, `docs/user/*`, `docs/security/security-model.md` | 0.6.0 docs |
| `docs/releases/0.6.0.md`, `docs/operations/cut-lists-owner-checks.md` | Release notes, SC-007 runbook |

## 4. What Changed

- **Feature 006**, commits `79ea94b` … `da8c7ec`:
  - US1 chapters (`b370474`–`bd75853`);
  - US2 timecode and frame numbers (`6c0c953`–`290e94f`);
  - US3 EDLs (`c832e6b`);
  - US4 YouTube text and LosslessCut CSVs (`e0ffa62`);
  - US5 dry run and desktop list view (`386f0bc`);
  - Phase 8 (`da8c7ec`), then T065.
- **Fix found along the way** (`ea0e0ce`): MP4 sources with a `tmcd` timecode track couldn't be
  cut to MP4. Clips no longer copy the source's `timecode` tag in any container (a behaviour
  change, in the notes; roadmap item 29 is writing each clip's real start timecode).
- **Final review (T064)**:
  - C8-M1 (fixed): drop-frame and non-drop-frame positions no longer mix with the start
    timecode's kind, and an EDL whose `FCM` disagrees is refused once.
  - P8-1 (fixed): a manifest's `cut_list` was read through a symlink that passed the extension
    check. The desktop now reads the canonical path it checked.
  - S8-L1–L4 (fixed): UNC paths refused, display-safe entry names, tab/CR CSV guard.
  - Kept as roadmap item 30: S8-L5, S8-L6, C8-L2 and C8-L3.
- **T065**:
  - version 0.6.0 in both Cargo manifests, both lockfiles, `package.json`, its lock and
    `tauri.conf.json` (notices unchanged);
  - the notes were finalised;
  - the SC-007 runbook was written and checked against the real binary: a drop-frame EDL event
    `01:00:10;00 → 01:00:12;15` gave a 75-frame clip whose burned-in first and last frames read
    `01:00:10;00` and `01:00:12;14`.

## 5. What Failed and Why

- **Manifest cut-list bypass (P8-1)**: in the desktop app, a symlink named `cuts.txt` that
  pointed to a private file was read, and its first line was quoted in the error. The extension
  was checked on the link, not the target. A failing test came first; the fix is in `da8c7ec`.
- **`two_inputs_each_cut_their_own_events` broke after C8-M1**: the test applied a
  non-drop-frame EDL to the drop-frame fixture. The test now writes an `FCM` line for each
  source.
- **First-frame check by md5 failed**: accurate mode re-encodes, so the hashes differ. Frames
  were confirmed by PSNR instead (frames 262 and 499).
- **The desktop crate can't be checked in the MinGW cross-check**: its build needs the Windows
  ffmpeg resource. This is expected; CI's Windows jobs cover it.

## 6. Next Steps

1. Confirm CI is green on `da8c7ec` and on the T065 commit.
2. Owner check SC-007 (`docs/operations/cut-lists-owner-checks.md`). Fix any difference from
   research R4/R8 before the tag.
3. Windows desktop smoke test (roadmap, Release and Project Housekeeping).
4. Then tag `v0.6.0`, verify the `release.yml` artifacts, and publish the GitHub release. Update
   the notes' status, `CLAUDE.md` and the roadmap.
5. Dependabot PRs #53, #54, #56, #57 and #58: rebase or re-run them, and merge the green ones.
   Run `cargo xtask notices` after each lockfile change.
6. Housekeeping: the stale `crates/rmedia-core/bindings/` and roadmap item 30.
7. Owner checks still open: a Reddit comment GIF upload, the 002 two-phone test, +3 VMAF on real
   footage, and Windows code signing setup.
