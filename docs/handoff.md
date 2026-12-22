# Session Handoff

Last updated: 2026-12-21 (release dry run confirmed; written 2026-12-14). Written at each session close
([Closing a session](operations/session-close.md), step 6); it replaces the previous handoff.

## 1. Goal

This session built feature **006 Cut lists** (`specs/006-cut-lists/`, version 0.6.0) and
prepared it for release. The feature covers embedded chapters, YouTube chapter text, CMX3600
EDLs, LosslessCut CSVs, and SMPTE timecode and frame numbers, all feeding the existing clip
pipeline. After each story:

- the senior code reviewer and the security auditor reviewed it;
- every high and medium finding was fixed, and lows where cheap;
- the findings went into `specs/006-cut-lists/progress.md`.

The session ended by building the owner's SC-007 kit.

## 2. Current Status

- **006**: 65 of 65 tasks done. No high or medium review finding is open. The kept lows are
  roadmap item 30.
- **Version 0.6.0**:
  - set in every manifest; the notes are `docs/releases/0.6.0.md`;
  - **not tagged**: the tag waits for owner check SC-007 and the Windows desktop smoke test.
- **CI on `main`**:
  - green on `37b5ed6` (run 48943782415, every job, Windows included);
  - `dc05d7c`'s Ubuntu 22.04 job failed on a test-fixture race, fixed in `37b5ed6`;
  - green on the close commit `f8d6b8f` (run 49464577284, every job).
- **Release workflow**: the dry run 49003251022 on `37b5ed6` built every package, but its
  `checksums` job failed (section 5). The fix, `1701cc8`, is confirmed: dry run 49583264766 on
  `f8d6b8f` (2026-12-15) passed every job, and `checksums` found the 6 release files and wrote
  `SHA256SUMS`, the SBOM and the attestation.
- **SC-007 kit**: in `~/Downloads/rmedia-0.6.0-sc007/` (see `README-SC007.txt` there). It
  holds:
  - the Linux CLI unpacked, the Windows CLI zip and the 0.6.0 desktop installers;
  - the two test videos from runbook part 2, already made;
  - sha256 values, also recorded in `specs/006-cut-lists/checklists/validation.md`.

  The owner starts at part 3.
- **Dependabot**: PRs #53, #54, #56, #57 and #58 are open and untouched this session.

## 3. Files Involved

| File | Role |
|---|---|
| `specs/006-cut-lists/tasks.md`, `progress.md`, `checklists/validation.md` | Tasks (65/65), review findings, quickstart and release dry-run results |
| `crates/rmedia-core/src/cutlist/`, `plan/cutsource.rs`, `input/` | Parsers, time resolution, cut-list planning, manifests |
| `crates/rmedia-cli/`, `apps/desktop/` | CLI flags and exit 5; desktop **Cut by chapters…**, **Import cut list…** and path rules |
| `crates/rmedia-testkit/src/lib.rs` | Fixture side files written once, atomically (`37b5ed6`) |
| `.github/workflows/release.yml`, `docs/operations/build-and-release.md` | Upload leaves out Tauri's `linuxdeploy` helpers (`1701cc8`) |
| `docs/releases/0.6.0.md`, `docs/operations/cut-lists-owner-checks.md` | Release notes; SC-007 runbook |
| `CLAUDE.md`, `docs/roadmap.md`, `docs/README.md`, `README.md` | Status, release item, docs index |

## 4. What Changed

- **Feature 006**, commits `79ea94b` … `386f0bc`, one or more per story:
  - US1 chapters (`b370474`–`bd75853`);
  - US2 timecode and frame numbers (`6c0c953`–`290e94f`);
  - US3 EDLs (`c832e6b`);
  - US4 YouTube text and LosslessCut CSVs (`e0ffa62`);
  - US5 resolved-list view (`386f0bc`).
- **`ea0e0ce`**: MP4 sources with a timecode track can be cut. Clips no longer copy the
  `timecode` tag; this behaviour change is in the release notes.
- **`da8c7ec`**, Phase 8 (T062–T064):
  - docs across the CLI, JSON, file-format, IPC, user and security pages;
  - the quickstart run, with every scenario passing;
  - final-review fixes: C8-M1 (drop-frame and non-drop-frame don't mix with the start
    timecode's kind), P8-1 (desktop manifest cut lists judged by their canonical path),
    S8-L1–L4.
- **`dc05d7c`**, T065 release prep:
  - version 0.6.0 in every manifest and lockfile (notices unchanged);
  - the notes renamed from `0.6.0-dev.md`;
  - the SC-007 runbook, checked against the real binary.
- **`37b5ed6`**: test fixtures write their side files once, through a temp file renamed into
  place.
- **`1701cc8`**: the release upload leaves out `bundle/appimage/tools/**`.

## 5. What Failed and Why

- **CI run 48934889351 (`dc05d7c`), `test (ubuntu-22.04, bundled engine)`**:
  - Failure: three `tests/chapters.rs` tests failed with ffmpeg reporting "Invalid data found
    when processing input" on `chapters5.mkv.meta`.
  - Cause: tests that build the same fixture in parallel each rewrote that file in place, and
    another test's ffmpeg read it while it was empty.
  - Fix: `37b5ed6`, green in CI. The race never reproduced locally, even before the fix.
- **Release dry run 49003251022 (`37b5ed6`), `checksums`**:
  - Failure: `test "$(ls release | wc -l)" -eq 6` failed with 8 files.
  - Cause: Tauri 2.13's bundler keeps `linuxdeploy-07333c6-x86_64.AppImage` and
    `linuxdeploy-plugin-appimage.AppImage` in `bundle/appimage/tools/`, and the upload pattern
    `bundle/**/*.AppImage` took them.
  - Effect: the run has no `SHA256SUMS` and no attestation. Without the fix, the tag build would
    have failed the same way.
  - Fix: `1701cc8`, confirmed by dry run 49583264766 (2026-12-15).
- **My CI watchers misfired twice**:
  - one stopped on Dependabot runs, because it filtered by commit but not by workflow;
  - one looped forever, because `pgrep -f` matched its own command line.

  Watch a run by its id (`gh run view ID`) instead.
- **Phase 8 (earlier, fixed in `da8c7ec`)**:
  - the P8-1 symlink bypass;
  - `two_inputs_each_cut_their_own_events` broke after C8-M1, because the test applied a
    non-drop-frame EDL to a drop-frame fixture;
  - the md5 first-frame check couldn't work after a re-encode, so PSNR was used instead.

## 6. Next Steps

1. Owner check SC-007 (`docs/operations/cut-lists-owner-checks.md`, kit in
   `~/Downloads/rmedia-0.6.0-sc007/`, starting at part 3). Fix any difference from research
   R4/R8 before the tag.
2. Windows desktop smoke test with the 0.6.0 installers from the kit. It covers the Tauri 2.13
   and `process-wrap` 11 updates.
3. Tag `v0.6.0`, verify the tag build's checksums and attestations, and publish the GitHub
   release, after asking the owner. Then mark the notes released and update `CLAUDE.md` and the
   roadmap.
4. Dependabot PRs #53, #54, #56, #57 and #58: rebase or re-run them, and merge the green ones.
   Run `cargo xtask notices` after each lockfile change.
5. Housekeeping: the stale `crates/rmedia-core/bindings/` and roadmap item 30.
6. Owner checks still open: a Reddit comment GIF upload, the 002 two-phone test, +3 VMAF on real
   footage, and Windows code signing setup.
