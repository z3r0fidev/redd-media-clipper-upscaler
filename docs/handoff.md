# Session Handoff

Last updated: 2026-12-10. Written at each session close
([Closing a session](operations/session-close.md), step 6); it replaces the previous handoff.

## 1. Goal

Start feature **006 Cut lists** (`specs/006-cut-lists/`, version 0.6.0): new ways to say where to
cut (embedded chapters, YouTube chapter text, CMX3600 EDL, SMPTE timecode and frame numbers,
LosslessCut CSV), all feeding the existing clip pipeline. This session: settle the spec's open
questions, then plan the feature. Also: add a handoff file to the session-close checklist, and
get `main` green again.

## 2. Current Status

- **006 spec**: clarified (3 questions, 2026-12-10); no open markers; the spec quality checklist
  passes 16/16.
- **006 plan**: done (2026-12-10): `plan.md`, `research.md` (R1–R12), `data-model.md`,
  `quickstart.md` and six contracts. Constitution check passes before and after design; four
  additions are justified in Complexity Tracking. Next is `/speckit-tasks`.
- **CI on `main`**: red since the scheduled run of 2026-12-07 (run 47899021573): `cargo-deny`
  advisories (see section 5). Fixed locally by the lockfile updates in section 4; the local gate
  (fmt, clippy, workspace tests, desktop check, Windows cross-check) is being run before the push.
- **Dependabot**: PRs #52–#56 open (2026-12-10); all fail `cargo-deny` for the same reason as
  `main`. They should pass once the lockfile fix is on `main` and they are rebased.
- **Releases**: latest is v0.5.0 (2026-11-23). Dependency upkeep since then is unreleased.

## 3. Files Involved

| File | Role |
|---|---|
| `specs/006-cut-lists/spec.md` | The 006 spec, with the new Clarifications section |
| `specs/006-cut-lists/checklists/requirements.md` | Spec quality checklist (16/16) |
| `specs/006-cut-lists/plan.md`, `research.md`, `data-model.md`, `quickstart.md` | Plan, decisions R1–R12, types, checks per success criterion |
| `specs/006-cut-lists/contracts/` | `time-grammar.md`, `cli.md`, `cut-list-formats.md`, `manifest.md`, `json-output.md`, `tauri-commands.md` |
| `CLAUDE.md` | Active plan now 006; 006 summary; handoff pointer |
| `research/01-clipping-and-discovery.md` | Timecode, EDL, YouTube chapter and LosslessCut research; [verify] items to confirm in planning |
| `docs/operations/session-close.md` | Session-close checklist; new step 6 (this file) |
| `docs/handoff.md`, `docs/README.md` | This file and its docs-index entry |
| `Cargo.lock`, `apps/desktop/src-tauri/Cargo.lock` | serde_json and serde updates |

## 4. What Changed

- **006 clarifications** (`spec.md`, Session 2026-12-10):
  1. An EDL's events apply only to the one video the user names; events for other clips or reels
     are skipped with a reason (FR-009, Assumptions).
  2. Drop-frame timecode is written only `HH:MM:SS;FF`; `HH:MM:SS.FF` was dropped because
     `00:01:30.50` already means 90.5 s and FR-005 forbids changing it (FR-001, Edge Cases).
  3. A dissolve or wipe's incoming clip is cut over its full source in–out range, transition
     frames included; the dry run notes the transition (FR-008, Story 3 scenario 6).
- **006 plan decisions** (`research.md`):
  - Frame numbers are written `1234f` (0-based). Timecode uses the nominal rate.
  - The start timecode is read from the video stream, then the format, then the `tmcd` tag, and
    `--start-timecode` overrides it.
  - Accurate and smart cuts from frame references use half-frame boundaries.
  - Chapters come from `-show_chapters` in the existing probe. `NO_CHAPTERS` has the new exit
    code 5.
  - EDLs:
    - source timecode is absolute, with the start timecode subtracted;
    - all events apply when they name one source, otherwise only those matching the file name,
      or the source picked with `--edl-source`;
    - seven skip codes.
  - LosslessCut CSV follows RFC 4180. `losslesscut-frames` must be named.
  - The kind is set with `--list-kind`. `auto` never guesses YouTube text.
- **Session-close checklist**: new step 6, "Write the Handoff File", with six sections (goal,
  status, files, changes, failures, next steps); the report became step 7.
- **Dependencies**: `serde_json` 1.0.154 → 1.0.157 and `serde`/`serde_core`/`serde_derive`
  1.0.229 → 1.0.230 in both lockfiles; `cargo deny check advisories` passes in both workspaces.
- Commits: `68bfa69` (serde lockfile fix), then the 006 clarifications, plan and this handoff
  (the commit after it). Local gate on both: fmt, clippy, 642 workspace tests, desktop check and
  the Windows type-check all pass. Not pushed yet.

## 5. What Failed and Why

- **Scheduled CI on `main`, 2026-12-07 (run 47899021573)**: `cargo-deny` failed on
  RUSTSEC-2026-0649 (deserialising `RawValue` from a `Map` skips JSON validation) and
  RUSTSEC-2026-0650 (stack overflow parsing untrusted input), both in serde_json 1.0.154. New
  advisories against a pinned lockfile; nothing in the code changed. After updating serde_json,
  `cargo-deny` also flagged serde 1.0.229 (and `serde_core`, `serde_derive`) as yanked. Both are
  fixed by the updates in section 4.
- **Dependabot PRs #52–#56**: `cargo-deny` fails on each for the same reason (the advisory check
  reads the merged lockfile, which still had the old serde crates).
- **PR #55, Windows test job (run 48532011451)**: `bench_sc001_fast_clip_1080p_under_5s` took
  9.37 s against its 5 s limit (`crates/rmedia-core/tests/bench.rs:28`). It's a wall-clock
  benchmark on a shared GitHub Windows runner; the PR's updates (fs4, sha2, which, cc,
  serde_json) don't touch the clip path. Treat as runner noise; re-run, and if it recurs, consider
  a looser bound or skipping the timing assert on CI's Windows runner.

## 6. Next Steps

1. Push `main` (2 commits ahead); confirm CI on `main` is green. Then rebase or re-run Dependabot PRs #52–#56 and merge the green ones (re-run #55's
   Windows job).
2. `/speckit-tasks`, then `/speckit-analyze`, for 006.
3. Before the next release: a Windows desktop smoke test of the Tauri 2.13 and `process-wrap` 11
   changes (roadmap, Release and Project Housekeeping).
4. Owner check SC-007 (after 006 is built): EDLs exported from DaVinci Resolve and Premiere (NDF
   and DF) and a current LosslessCut CSV. The EDL rules in `research.md` R4 are UNCONFIRMED
   against real exports until then.
5. Owner checks still open: a Reddit comment GIF upload, the 002 two-phone test, +3 VMAF on real
   footage, Windows code signing setup.
