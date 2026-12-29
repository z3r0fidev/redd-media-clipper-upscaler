# Session Handoff

Last updated: 2026-12-29. Written at each session close
([Closing a session](operations/session-close.md), step 6); it replaces the previous handoff.

## 1. Goal

This session followed up on the 2026-12-14 close of feature **006 Cut lists**
(`specs/006-cut-lists/`, version 0.6.0, built and not yet released). It had three aims:

- confirm the release-workflow fix `1701cc8` with a `release.yml` dispatch;
- record the result;
- close the session over a green `main`, which first needed a dependency fix (section 5).

The previous handoff (in git history at `d278eba`) describes the 006 build itself.

## 2. Current Status

- **006**: 65 of 65 tasks done. No high or medium review finding is open. The kept lows are
  roadmap item 30.
- **Version 0.6.0**:
  - set in every manifest; the notes are `docs/releases/0.6.0.md`;
  - **not tagged**: the tag waits for owner check SC-007 and the Windows desktop smoke test.
- **Release workflow**: confirmed. Dry run 49583264766 on `f8d6b8f` (2026-12-15) passed every
  job. `checksums` found the 6 release files and wrote `SHA256SUMS`, the SBOM and the
  attestation. A dispatch publishes nothing; the tag build makes the release files.
- **CI on `main`**:
  - `d278eba` was green on push (run 50973907731);
  - the weekly scheduled run on it (52337084405, 2026-12-28) failed cargo-deny on the desktop
    lockfile, fixed in `7f265a4` (section 5);
  - `7f265a4` is green (run 52546933936).
- **SC-007 kit**: in `~/Downloads/rmedia-0.6.0-sc007/` (see `README-SC007.txt` there). It
  holds:
  - the Linux CLI unpacked, the Windows CLI zip and the 0.6.0 desktop installers;
  - the two test videos from runbook part 2;
  - sha256 values, also recorded in `specs/006-cut-lists/checklists/validation.md`.

  The owner starts at part 3.
- **Dependabot**: PRs #53, #56, #59, #62 and #63 are open and untouched. #54, #57 and #58
  were closed and replaced by Dependabot.

## 3. Files Involved

| File | Role |
|---|---|
| `apps/desktop/src-tauri/Cargo.lock`, `THIRD_PARTY_NOTICES.md` | `field-offset` 0.3.6 → 0.3.8 (`7f265a4`) |
| `specs/006-cut-lists/checklists/validation.md` | Release dry-run results, both runs |
| `docs/roadmap.md`, `docs/handoff.md` | Release item and status |
| `.github/workflows/release.yml`, `docs/operations/build-and-release.md` | The confirmed `1701cc8` upload rule |
| `docs/operations/cut-lists-owner-checks.md`, `docs/releases/0.6.0.md` | SC-007 runbook; release notes (next steps) |

## 4. What Changed

- **Release dispatch 49583264766** on `f8d6b8f`: every job passed, confirming `1701cc8`.
- **`d278eba`**: records the confirmed fix in the handoff, the roadmap and `validation.md`.
- **`7f265a4`**: `field-offset` 0.3.6 → 0.3.8 in the desktop lockfile (it also drops
  `rustc_version`); notices regenerated. Local checks: cargo-deny ok, desktop clippy clean,
  desktop tests 40/40.
- **The close commit**: this handoff, the roadmap date and the Obsidian notes.

## 5. What Failed and Why

- **Weekly CI run 52337084405 (`d278eba`), `cargo-deny (apps/desktop/src-tauri/Cargo.toml)`**:
  - Failure: `error[yanked]: detected yanked crate` for `field-offset`; advisories FAILED.
  - Cause: `field-offset` 0.3.6, pulled in by gtk 0.19 through Tauri's Linux backend, was
    yanked on crates.io. No code changed; the scheduled run picks up new advisory data.
  - Fix: `7f265a4`.
- **One desktop test failed once locally** (first `cargo test` run, without `RMEDIA_FFMPEG`
  set): 23 of 24 in the integration binary passed. It passed in four runs since, with and
  without the bundled engine, so the failing test wasn't named. Watch for a flaky desktop test.
- **Release dry run 49003251022 (earlier, `37b5ed6`)**: `checksums` found 8 files; fixed in
  `1701cc8` and confirmed by 49583264766.

## 6. Next Steps

1. Owner check SC-007 (`docs/operations/cut-lists-owner-checks.md`, kit in
   `~/Downloads/rmedia-0.6.0-sc007/`, starting at part 3). Fix any difference from research
   R4/R8 before the tag.
2. Windows desktop smoke test with the 0.6.0 installers from the kit. It covers the Tauri 2.13
   and `process-wrap` 11 updates.
3. Tag `v0.6.0`, verify the tag build's checksums and attestations, and publish the GitHub
   release, after asking the owner. Then mark the notes released and update `CLAUDE.md` and the
   roadmap.
4. Dependabot PRs #53, #56, #59, #62 and #63: rebase or re-run them, and merge the green ones.
   Run `cargo xtask notices` after each lockfile change.
5. Housekeeping: the stale `crates/rmedia-core/bindings/` and roadmap item 30.
6. Owner checks still open: a Reddit comment GIF upload, the 002 two-phone test, +3 VMAF on real
   footage, and Windows code signing setup.
