# Implementation Plan: Cut Lists From Timecode, Chapters and EDL

**Branch**: `006-cut-lists` (work happens on `main`) | **Date**: 2026-12-10 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/006-cut-lists/spec.md` (clarified 2026-12-10)

## Summary

This feature adds **cut lists**: new places for rmedia to get cut points. Each one is read,
checked and turned into the same clips that a clip list gives today. Everything after that
(fast, accurate and smart cutting, `--upscale`, `--gif`, `--fit`, naming, verify, the desktop
queue) is unchanged.

**How the core does it** (decisions and evidence in [research.md](./research.md)):

- **New time forms (R1–R3).**
  - Timecode is `HH:MM:SS:FF`, or `HH:MM:SS;FF` for drop-frame. `;` is the only drop-frame mark.
  - A frame number is written `1234f` and counts from 0.
  - Each form is parsed without the source into a `TimeRef`. It is resolved after the probe,
    against the source's rational frame rate and its start timecode. The tag is read in this
    order: video stream, then format, then `tmcd`, matching the key without regard to case.
    `--start-timecode` overrides it.
  - Every form valid today parses to `TimeRef::Clock`, the same value as before (FR-005).
- **Frame-exact cuts (R5, revised after the senior review).** A resolved time is the frame's
  exact start, rounded down to the microsecond, and every decision and display uses it.
  - The half-frame bias goes only into ffmpeg-facing fields: seeks, trims, durations, and smart
    cut's head and tail parts.
  - Smart cut's keyframe checks use a half-frame tolerance, so a frame cut on a keyframe stays
    copy-only.
  - This applies only to clips written as timecode or frame numbers.
- **Sources.**
  - **Chapters (R6).** They come from `-show_chapters`, added to the existing probe call, with
    exact times from the integer pair and `time_base`, shifted by the zero point.
    `--chapters`, `--chapters-select 2,4-6` and `--chapters-title` select them. A video without
    chapters gives a `NO_CHAPTERS` warning. When no video has chapters, the warnings become
    errors and the run exits with the new code 5.
  - **YouTube text (R7).** Only used with `--list-kind youtube`. Lines without a time, and times
    out of order, are refused. YouTube's own rules (first chapter at 0:00, at least 3 chapters,
    at least 10 s each) only give warnings.
  - **CMX3600 EDL (R4).**
    - Lines have 8 or 9 fields. `FCM:` sets drop-frame or not for the events after it.
    - Source in and out are absolute timecode, with the file's start timecode subtracted.
    - A dissolve or wipe's incoming clip is cut over its full source range (Clarification 3).
    - Events apply to the named video (Clarification 1). If all video events name one source,
      all of them apply. With several inputs, or several sources named, only the events matching
      each file name are kept. `--edl-source` picks one.
    - Seven skip codes cover what isn't a cut of the video.
  - **LosslessCut CSV (R8).** It follows RFC 4180 and LosslessCut's own header rule. An empty
    end, or `undefined`, means the end of the video. `losslesscut-frames` has to be named,
    because frame numbers can't be told apart from seconds.
- **Naming the kind (R9).** Today's `--list FILE`, plus `--list-kind`, which defaults to `auto`.
  `auto` recognises an `.edl` file, a `TITLE:` or `FCM:` header, or LosslessCut's header, and
  never guesses YouTube text. Manifests gain `chapters`, `cut_list` and `start_timecode`.
- **Where (R10).** `SourceRequest.clips` becomes `cuts: CutSource`, and `SourceRequest` gains
  `start_timecode`. Expansion and resolution live in a new `plan/cutsource.rs`.
  - Files are parsed and checked completely before the engine runs, as clip lists are now.
  - `plan_source` already probes each source. It now builds a `TimeBase`, expands and resolves
    the entries, lists the skipped ones with their codes, and gives `plan_clip` today's
    `ClipRequest`.
  - A source with only clock times skips all of that (SC-005).
- **Showing it (FR-017, FR-018).**
  - Each dry-run job gets `origin`, plus `written`, `frames` and `transition` where they apply.
  - A new top-level `cut_lists[]` lists each source with its skipped entries and reason codes.
  - `"schema": 1` stays: keys are only added.
- **Desktop (FR-019).** New commands `resolve_time`, `chapters`, `load_cut_list` and
  `cut_by_chapters`, each a thin call into the core.
  - Imports are expanded through core into explicit, editable clip rows, each carrying a `from`
    origin.
  - The desktop gets **Cut by chapters…**, **Import cut list…**, timecode in the time fields,
    and the origin on queue rows.

## Technical Context

**Language/Version**: Rust 1.94 (edition 2024); TypeScript 6 + Svelte 5 for the desktop changes.

**Primary Dependencies**: no new crates, sidecars or engine features:
- `csv` (already in `rmedia-core`) for LosslessCut files;
- hand-written parsers for timecode, YouTube text and EDL;
- `ffprobe -show_chapters`, available in every supported FFmpeg (≥ 6.1).

**Storage**: files only. Cut-list files are read, never written. No new settings.

**Testing**: `cargo test`, with:
- **table-driven unit tests** (constitution III):
  - the time grammar (today's forms unchanged, plus every new form and error);
  - the drop-frame arithmetic: R1's vectors, and SC-002's generated 24 h table at 29.97 and
    59.94;
  - each cut-list parser, including malformed input (SC-004);
  - EDL source matching and skip codes;
  - chapter selection;
- **lavfi fixtures, no binary files.** New `testkit::Fixture`s:
  - MKV and MP4 with 5 chapters and Unicode titles (R6), plus a 20-chapter source (SC-003);
  - sources with start timecode: 30000/1001 drop-frame, 25 fps NDF, and MKV with an upper-case
    `TIMECODE` tag;
  - the rate matrix: 23.976, 24, 25, 29.97, 30, 50, 59.94 and 60, in MKV and MP4;
  - VFR, reusing `VfrMp4`.

  EDL, YouTube and CSV files are written by the tests as strings.
- **integration tests** for SC-001's frame matrix. testsrc2 burns in a frame counter, and the
  test decodes the first and last frame of each output in accurate and smart modes, and checks
  fast mode's keyframe rule.
- `plan_unchanged_for_clock_times` for SC-005: plans built from inputs valid in 0.5.0 are
  compared with their 0.5.0 form.
- insta snapshots of the dry-run text and JSON for each source kind.
- a desktop `bridge.rs` test that the CLI and the desktop give the same clips (SC-006).

**Target Platform**: Linux x86_64 and Windows 10/11 x86_64.

**Project Type**: Rust workspace (library, CLI, Tauri desktop app, xtask). No new crate.

**Performance Goals**:

| Goal | Target |
|---|---|
| Parse and check a cut list | linear; a 16 MiB file well under 1 s |
| Dry run of 20 chapters | < 5 s (SC-003): one probe, no packet reading |
| Frame numbers on VFR | reads packets only up to the highest frame asked; chunked; cancels within 2 s |
| Everything else | as 001–005 |

**Constraints**:
- The meaning of every time valid today is unchanged (FR-005, FR-020).
- A cut list is checked completely before anything is cut (FR-012).
- Sources are never written; every tool gets an argv through `exec::process`.
- Inputs are capped at 16 MiB, must be UTF-8, and may start with a BOM.

**Scale/Scope**: single user; lists of up to thousands of entries (an EDL of 1,000 events is a
test case); a 2-hour source with 20 or more chapters.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Gate | Pre-design | Post-design |
|---|---|---|---|
| I. One Core, Thin Surfaces | Parsing, resolving and expanding all live in `rmedia-core` | PASS | PASS. The CLI flags and desktop commands only build `CutSource` and `TimeRef` text, and call core ([contracts/cli.md](./contracts/cli.md), [contracts/tauri-commands.md](./contracts/tauri-commands.md)) |
| II. CLI-First, Scriptable | Every source works from the CLI first; `--dry-run`/`--json`; stable exit codes | PASS | PASS. JSON only adds keys ([contracts/json-output.md](./contracts/json-output.md)). New exit code 5 (`NO_CHAPTERS`), which the spec asks for as a distinct code; documented in the CLI reference |
| III. Test-First with Real Media | Table-driven parser tests including malformed input; lavfi fixtures; ffprobe-checked outputs | PASS | PASS. Every SC has a test (quickstart). Chapter and timecode fixtures are made by ffmpeg at test time; no binary fixtures |
| IV. Linux = Windows | No shell; Unicode and Windows-safe names; CRLF and BOM | PASS | PASS. Names go through today's sanitiser and collision rules; parsers accept CRLF; testkit writes `ffmetadata` from Rust |
| V. Inputs Are Sacred | Cut-list files and sources only read | PASS | PASS. No writer for any cut-list format (spec: import only) |
| VI. Graceful Degradation | No video stream, no chapters, no timecode tag → clear messages | PASS | PASS (exit 3 or 5 with reasons; a missing tag means `00:00:00:00`) |
| VII. Simplicity & Evidence | Decisions cite `research/01` and R1–R12; no new crate or format writer | PASS | PASS. See Complexity Tracking |
| Licensing | No new components | PASS | PASS |
| Presets as data | Not affected | PASS | PASS |

No unjustified violations.

## Project Structure

### Documentation (this feature)

```text
specs/006-cut-lists/
├── spec.md               # clarified 2026-12-10
├── plan.md               # this file
├── research.md           # R1–R12
├── data-model.md
├── quickstart.md         # checks per success criterion
├── contracts/
│   ├── time-grammar.md
│   ├── cli.md
│   ├── cut-list-formats.md
│   ├── manifest.md
│   ├── json-output.md
│   └── tauri-commands.md
├── checklists/requirements.md
└── tasks.md              # /speckit-tasks
```

### Source Code (repository root)

```text
crates/rmedia-core/src/
├── time.rs                  # TimeRef, EndRef, Timecode parsing (R1, R3); Ts unchanged
├── cutlist/                 # new
│   ├── mod.rs               # CutList, CutEntry, EntryEnd, SkippedEntry, CutListKind, load(kind=auto…)
│   ├── timebase.rs          # TimeBase::from_probe, resolve (DF arithmetic, start timecode, VFR frames)
│   ├── chapters.rs          # ChapterSelect, expand MediaInfo.chapters → entries (R6)
│   ├── youtube.rs           # R7
│   ├── edl.rs               # R4: events, FCM state, transitions, source identity, skip codes
│   └── losslesscut.rs       # R8 (csv crate), seconds and frames
├── probe.rs                 # -show_chapters; MediaInfo.chapters, timecode tag (case-insensitive)
├── request.rs               # SourceRequest.cuts: CutSource; Origin: chapter, edl_event, list_line
├── error.rs                 # IssueCode::NoChapters; SkipCode
├── input/cliplist.rs        # lines use TimeRef/EndRef
├── input/manifest_json.rs   # chapters, cut_list, start_timecode; TimeRef times
├── input/manifest_csv.rs    # new columns (contracts/manifest.md)
├── plan/cutsource.rs        # new: TimeBase per source, expand chapters/lists, resolve, skipped → issues
├── plan/planner.rs          # plan_source calls cutsource; half-frame bias in seek/trim args (R5)
├── plan/mod.rs              # NO_CHAPTERS promotion when nothing was planned; Plan::no_chapters_only
├── smart/mod.rs, smart/args.rs   # half-frame tolerance in check; bias in head/tail spans (R5)
├── plan/model.rs            # job origin/written/frames/transition; Plan.cut_lists
└── smart/keyframes.rs       # packet reading up to a frame count (VFR frame numbers)

crates/rmedia-testkit/src/   # chapter, timecode, rate-matrix fixtures (ffmetadata from Rust)

crates/rmedia-cli/src/
├── main.rs                  # --chapters, --chapters-select, --chapters-title, --list-kind, --edl-source, --start-timecode; exit 5
├── commands/clip.rs         # build CutSource; usage errors
└── render.rs                # dry-run text: origin, written time, skipped list

apps/desktop/src-tauri/src/  # commands.rs, ops/: resolve_time, chapters, load_cut_list, cut_by_chapters
apps/desktop/src/lib/        # Cut by chapters…, Import cut list…, time fields, queue origin

docs/                        # cli-guide (Write Times, cut lists), cli-reference, file-formats,
                             # json-output, desktop-guide, releases/0.6.0-dev.md
```

**Structure Decision**: the existing workspace. One new core module (`cutlist/`) holds the
formats. The type changes are confined to `time.rs`, `request.rs` and the planner's entry point.

## Phases (for /speckit-tasks)

| Phase | Story | Content |
|---|---|---|
| 1 Setup | — | Baseline (green `main`), version `0.6.0-dev`, `cutlist/` scaffolding |
| 2 Foundational | — | SC-005 guard first; `TimeRef`/`EndRef` with today's forms unchanged; the refactor in three steps (time types, `CutSource` + `Origin` + writers, job `origin` + bindings); probe chapters and timecode tag; codes; chapter fixtures |
| 3 US1 (MVP) | P1 | Chapters: expand (zero point), select, `NO_CHAPTERS` warning → exit 5, names, folder runs, dry-run origin and `cut_lists[]` |
| 4 US2 | P2 | Timecode and `Nf` everywhere: DF arithmetic (SC-002 table), `TimeBase`, start timecode, `--start-timecode`, VFR frame index, half-frame args and smart tolerance, rate fixtures, SC-001 frame matrix, manifests' times |
| 5 US3 | P3 | EDL: parser, FCM state, transitions, source matching, `--edl-source`, skip codes |
| 6 US4 | P4 | YouTube text and LosslessCut (both variants), `--list-kind` and `auto` |
| 7 US5 | P5 | Dry-run text and JSON completed for every kind (`written`, `frames`, `transition`, skipped); manifests (`chapters`, `cut_list`, CSV columns); desktop commands and UI; CLI = desktop test |
| 8 Polish | — | Docs, quickstart run, final reviews (each story also ends with its own senior and security review), release prep for 0.6.0, SC-007 runbook |

US2 is needed by US3 and US4 for frame-exact times, but US1 doesn't need it: chapters resolve to
`Ts` directly. So the MVP (US1) needs only Phases 1–2 and can ship on its own. The DF arithmetic,
`TimeBase` and the VFR index moved into US2 after the senior review (M5).

## Complexity Tracking

| Addition | Why needed | Simpler alternative rejected because |
|---|---|---|
| New exit code 5 (`NO_CHAPTERS`) | The spec asks for a distinct exit code (Story 1, scenario 3), so scripts can tell "no chapters" from bad input | Exit 3 would mix it with real input errors |
| Half-frame cut boundaries for frame-based clips (R5) | FR-002 asks for exact frames; container timestamps are rounded | Exact boundaries can drop or add a frame depending on the container's time base |
| `--start-timecode` override | EDLs made against an assumed `01:00:00:00` and files with missing or wrong tags (R2, R4) | Without it, such EDLs can't be imported at all |
| EDL source-identity rule (R4) | Editors write placeholder reels; Clarification 1 needs a rule that keeps the usual one-clip EDL working | Matching reels to file names alone skips every event of a typical Premiere EDL |
