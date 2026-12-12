---
description: "Task list for 006 Cut Lists From Timecode, Chapters and EDL"
---

# Tasks: Cut Lists From Timecode, Chapters and EDL

**Input**: Design documents from `specs/006-cut-lists/`

**Prerequisites**: plan.md, spec.md (clarified 2026-12-10), research.md (R1–R12),
data-model.md, contracts/, quickstart.md

**Status (2026-12-10)**: not started. Base: `main` at `d00c85f`. Revised the same day after
`/speckit-analyze` and the senior design review:
- a review at the end of every story;
- the refactor split into three steps;
- the drop-frame arithmetic, `TimeBase` and the VFR index moved into US2;
- research R5 revised (the bias goes in the ffmpeg args only, and smart cut gets a tolerance);
- `NO_CHAPTERS` raised as a warning and promoted to an error only when nothing was planned;
- the desktop expands imports into explicit clips.

**Tests**: REQUIRED. Constitution Principle III (test-first with real media) is non-negotiable.
- Within each story, write the test tasks first and confirm they FAIL before implementing.
- Parsers get table-driven unit tests that cover malformed input.
- Media comes from `rmedia-testkit` lavfi fixtures, and cut-list files are written by the tests
  as strings. No binary fixtures or engine binaries are committed.
- Run with `RMEDIA_FFMPEG`/`RMEDIA_FFPROBE` set to `binaries/rmedia-ff*-x86_64-unknown-linux-gnu`.

**Organization**:
- Grouped by user story, in priority order US1 → US5.
- Phase 2 changes the types and the probe **without changing any behaviour**. The SC-005 guard
  (T004) is written before anything else, so every later step is checked against it.
- Every story ends with a review task (constitution, Development Workflow).

## Format: `[ID] [P?] [Story] Description`
- **[P]**: can run in parallel (different files, no dependency on an incomplete task).
- Paths are relative to the repo root.
- Shorthand:

| Short | Path |
|---|---|
| `core/` | `crates/rmedia-core/src/` |
| `core-tests/` | `crates/rmedia-core/tests/` |
| `cli/` | `crates/rmedia-cli/src/` |
| `cli-tests/` | `crates/rmedia-cli/tests/` |
| `desk/` | `apps/desktop/src-tauri/src/` |
| `ui/` | `apps/desktop/src/lib/` |
| `kit/` | `crates/rmedia-testkit/src/` |

---

## Phase 1: Setup (Shared Infrastructure)

- [X] T001 Record the 0.5.0+ baseline in a new `specs/006-cut-lists/checklists/validation.md`:
  - workspace tests on the bundled engine, `RMEDIA_REQUIRE_FFMPEG=1`: 642 passed, 17 ignored
    (2026-12-10);
  - desktop tests: `apps/desktop/src-tauri` `cargo test` 35 passed; `apps/desktop` `npm test`
    55 passed in 9 files;
  - the MinGW Windows check, which is clean: `RUSTFLAGS="-D warnings" cargo check --workspace
    --all-targets --target x86_64-pc-windows-gnu --exclude rmedia-sr`;
  - 20 insta snapshots (list them).
- [X] T002 Create `docs/releases/0.6.0-dev.md` with a heading and an empty "Added" list. The
  manifests keep 0.5.0 until T065, as in 001–005: a pre-release version such as `0.6.0-dev` in
  `tauri.conf.json` breaks the Windows MSI bundle (WiX accepts only numeric versions).
- [X] T003 Scaffold `core/cutlist/` and `core/plan/cutsource.rs`:
  - `cutlist/mod.rs` declares `timebase`, `chapters`, `youtube`, `edl` and `losslesscut`;
  - each file holds only a module doc comment;
  - register `pub mod cutlist;` in `core/lib.rs` and `mod cutsource;` in `core/plan/mod.rs`;
  - `cargo build --workspace` must pass.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the new types, the refactor and the probe data that every story needs. There is no
user-visible change yet: every existing test passes, and T004's snapshots change only by the
`origin` key added in T010.

- [X] T004 Write the SC-005 guard first in `cli-tests/cutlist_unchanged.rs`:
  `plan_unchanged_for_clock_times`. Run `rmedia clip`/`batch --dry-run --json` (so the JSON goes
  through `render.rs`'s `plan_doc`) on:
  - a clip list using every 0.5.0 time form;
  - a JSON manifest and a CSV manifest with `upscale`, `gif` and `fit` rows;
  - a single `-s/-e` clip;
  - `rmedia upscale` and `rmedia gif` on a whole video.

  Redact `run_id` and the temp names, which are random, and snapshot each document with insta
  **before** T005. The snapshots may change only by the `origin` key added in T010 (accept that
  one change in T010).
- [X] T005 Test first, then add `TimeRef`, `EndRef` and `Timecode` (the grammar only) to
  `core/time.rs` ([contracts/time-grammar.md](./contracts/time-grammar.md), research R1 and R3).
  - Tests, as a table in `time.rs`:
    - every existing `Ts::parse` and `EndSpec::parse` case parses to `TimeRef::Clock` or
      `EndRef` with the same value;
    - `00:01:30.50` is `Clock(90.5 s)`;
    - `01:00:10:12` is NDF timecode and `00:09:59;28` is DF timecode;
    - `1234f` is `Frame(1234)` and `0f` is `Frame(0)`; `+150f` is a duration of 150 frames;
    - these are errors, each with a message: `00:61:00:00`, `24:00:00:00`, `00;00:10:12`,
      `00:00:10;12;3`, `12.5f`, `-5f`, `f12` and `1h2f`;
    - `1:0:0:0` equals `01:00:00:00`, because the written text isn't part of equality, while
      `written()` keeps each original.
  - Add `impl From<EndSpec> for EndRef` and `From<Ts> for TimeRef`, so test helpers keep working.
  - `Ts::parse` and `EndSpec::parse` keep their signatures and behaviour. For the new forms they
    return the error "timecode and frame numbers need a source", which is tested.
- [X] T006 [P] Test first, then extend the probe in `core/probe.rs` (research R2, R6):
  - add `-show_chapters` to the existing ffprobe argv;
  - add `MediaInfo.chapters: Vec<Chapter { number: u32, start: Ts, end: Ts, title: Option<String> }>`.
    Numbers are 1-based, in file order. Times are exact and on the container timeline, taken
    from the integer `start`/`end` and `time_base`, saturating. The title key is matched without
    regard to case;
  - add `MediaInfo.timecode_tag: Option<String>`, from the video stream's tags, then the format
    tags, then a `tmcd` data stream, with keys matched without regard to case;
  - mark both `#[serde(skip_serializing_if = …)]`, so `info` JSON and `bindings/MediaInfo.ts`
    are unchanged when they're empty;
  - add unit tests in `parse_probe_json` with committed JSON strings: an MKV with UID ids and an
    upper-case `TIMECODE`, an MP4 with time base 1/44100 and a `tmcd` stream, no chapters, and a
    missing title;
  - update the probe argv snapshot if one exists, and regenerate the bindings.
- [X] T007 [P] Add chapter fixtures in `kit/fixtures.rs`. The testkit writes the ffmetadata
  file from a Rust string and runs ffmpeg through the tool path. Each fixture is short and is
  cached like the existing ones:
  - `Chapters5Mkv` and `Chapters5Mp4`: 10 s, 25 fps, with audio, and R6's 5 chapters with the
    titles `Intro \= café`, `日本語 / slash: "q"`, `Émoji 🎬`, `a/b:c*?` and `Outro`. Add an
    ESC/ANSI character to one title for display sanitising;
  - `Chapters20Mkv`: 40 s, 20 chapters of 2 s;
  - `ChaptersDupTitles`: 3 chapters titled `Part`;
  - `ChapterZeroLen`: one zero-length chapter, with no other chapter starting at the same time;
  - `ChaptersOffsetMp4`: an MP4 whose first video frame isn't at 0 (`-itsoffset 0.5` on the
    video input), with chapters, for the zero-point shift.
- [X] T008 Refactor step 1 of 3 (time types). `ClipRequest.start` becomes `TimeRef` and `end`
  becomes `EndRef` in `core/request.rs`.
  - Update every constructor: `cli/commands/clip.rs`, `upscale.rs` and `gif.rs`,
    `core/input/cliplist.rs`, `manifest_json.rs` and `manifest_csv.rs`, `core/upscale/preview.rs`,
    `desk/ops/`, and `core-tests/common/mod.rs` (`request()`/`clip()`; one fix there carries
    about 40 integration tests).
  - In `plan_source` (`core/plan/planner.rs`), resolve `TimeRef::Clock` to its `Ts`. Any other
    variant gives `INVALID_INPUT` "not supported yet" for now.
  - Compute `whole` (`start == 0 && end == EndOfMedia`) from the resolved values, so the
    whole-video paths of upscale (`cli/commands/upscale.rs`) and gif (`gif.rs`) still work.
  - All tests pass, and T004 is unchanged.
- [X] T009 Refactor step 2 of 3 (sources). In `core/request.rs`:
  - replace `SourceRequest.clips` with `cuts: CutSource`, adding only the
    `CutSource::Clips(Vec<ClipRequest>)` variant for now;
  - add `SourceRequest.start_timecode: Option<StartTimecode>`;
  - add the new `Origin` variants (`Chapter`, `EdlEvent`, `ListLine`);
  - make `BatchRequest::resolved()` yield the source's options once for non-`Clips` sources, so
    `needs_capability_check()` and `batch`'s `--upscale` checks keep working.

  Update the consumers:
  - `cli/commands/batch.rs` lines ~82, ~90 and ~105 (`s.clips.len()` in the
    `--continue-on-missing` message);
  - `core/input/manifest_json.rs` `write()` and the CSV writer (`manifest_csv.rs` ~574–614);
  - `core/upscale/preview.rs`;
  - `desk/ops/queue.rs`.

  Move the per-source loop of `plan_source` into `core/plan/cutsource.rs`
  (`expand_and_resolve`), so later stories don't grow `planner.rs`. Behaviour is unchanged.

  Done 2026-12-11. The loop is `Planner::plan_cuts`. Pulled forward from T010/T011, because
  `Origin::ListLine` and `Origin`'s `Display` need them: `CutListKind`, `display_safe` (which
  strips whole ANSI sequences) and the three `origin_fields` arms in `cli/render.rs`. The field
  is `list_kind`, because `kind` is the serde tag (contracts/json-output.md).
- [X] T010 Refactor step 3 of 3 (showing origins).
  - Add `PlannedJob.origin`, set at its single construction site (`planner.rs` ~563).
  - In `cli/render.rs`, add `origin` (a tagged object) to `job_doc`, and give `origin_fields`
    the `chapter`, `edl_event` and `list_line` variants for issue origins (flattened, as today).
  - Run `cargo xtask gen-bindings` and commit the bindings, so CI's stale-bindings check stays
    green. Run `npm run check` in `apps/desktop`.
  - All tests pass. Accept the T004 snapshot change that only adds `origin`.
- [X] T011 Add the codes and the shared types:
  - in `core/error.rs`, `IssueCode::NoChapters` and `SkipCode` (`EMPTY_CHAPTER`,
    `NOT_SELECTED`, `EDL_AUDIO_ONLY`, `EDL_TRANSITION_OUTGOING`, `EDL_ZERO_LENGTH`, `EDL_KEY`,
    `EDL_SPEED_CHANGE`, `EDL_GENERATOR`, `EDL_OTHER_SOURCE`), each with `as_str` and
    serialisation tests;
  - in `core/cutlist/mod.rs`, `CutList`, `CutEntry`, `EntryEnd`, `EntryNote`, `SkippedEntry` and
    `CutListKind`, as in data-model.md;
  - in `core/plan/model.rs`, `Plan.cut_lists: Vec<CutListReport>`, serialised only when it isn't
    empty, and `Plan::no_chapters_only()` next to `engine_errors_only()`;
  - in `core/cutlist/mod.rs`, `display_safe(&str)`, which removes control characters and ANSI
    escapes, with unit tests;
  - regenerate the bindings.

**Checkpoint**: the workspace, desktop and Windows checks are green; T004's snapshots differ only
by `origin`. The user stories can start.

---

## Phase 3: User Story 1 - One clip per chapter (Priority: P1) 🎯 MVP

**Goal**: `rmedia clip VIDEO --chapters` cuts one clip per embedded chapter, named after its
title, with selection, `NO_CHAPTERS` (exit 5), folder runs, and the origin in the dry run.

**Independent Test**: `Chapters5Mkv`/`Chapters5Mp4` give 5 clips at the chapter times (±1 frame
by ffprobe), with safe and unique names. Selection, no chapters and folders behave as Story 1's
scenarios 1–5 say.

### Tests for User Story 1 (write first; they must fail)

- [X] T012 [P] [US1] Unit tests in `core/cutlist/chapters.rs`:
  - `ChapterSelect` parses `2,4-6` and refuses `0`, `4-2`, `x` and the empty list;
  - selecting by titles (case-insensitive) plus numbers gives the union;
  - a selection matching nothing is an error;
  - `expand(&[Chapter], zero, &ChapterSelect)` gives entries with `Origin::Chapter`, with times
    shifted by `zero` and clamped at 0;
  - a zero-length chapter becomes `EMPTY_CHAPTER`;
  - a missing title gives the name `Chapter 07`;
  - unselected chapters become `NOT_SELECTED`;
  - `{index}` is the chapter number.
- [X] T013 [P] [US1] `core-tests/cutlist_us1.rs` (real media):
  - `Chapters5Mkv` and `Chapters5Mp4` cut by chapters in accurate mode give 5 outputs. Each
    ffprobe duration matches its chapter within 1 frame. The names come from the titles, with
    `a/b:c*?` made safe on Windows. Every name is unique;
  - `ChaptersDupTitles` gives 3 distinct names;
  - `ChapterZeroLen` skips that chapter, listed with `EMPTY_CHAPTER`;
  - `ChaptersOffsetMp4`: each clip starts at its chapter minus the zero point (M1);
  - a source without chapters gives a `NO_CHAPTERS` **warning**. With only that source, the plan
    has no jobs and `no_chapters_only()` is true;
  - with two sources where one has no chapters, the other is cut, the first is reported, and the
    plan has no errors;
  - FR-013: `--mode smart`, `--fit reddit-video`, `--gif` and `--upscale` on chapter clips each
    plan without errors, and one chapter clip with `--gif` runs to a verified output.
- [X] T014 [P] [US1] `cli-tests/chapters.rs`:
  - `clip ch.mkv --chapters --dry-run` gives 5 lines with `chapter N "title"`, and the ANSI
    escape in a title isn't printed;
  - `--json` gives `jobs[].origin.kind == "chapter"` and `cut_lists[0].kind == "chapters"`;
  - `--chapters-select 2,4` gives 2 clips named `_002_` and `_004_`;
    `--chapters-title outro` gives 1;
  - `clip --chapters ch.mkv` (flag before the input) treats `ch.mkv` as the input;
  - no chapters gives exit 5 and writes nothing, in text and in `--json` mode;
  - `--chapters` with `--list` or `-s` gives exit 2; `--chapters` alone needs no `-s`;
  - a folder with a mix of sources gives exit 0 and lists the skipped source;
  - `batch` with a manifest of only chapterless `chapters` sources gives exit 5;
  - SC-003 timing: `Chapters20Mkv` gives 20 clips, and its dry run takes under 5 s.

  Done 2026-12-11 (`cli-tests/chapters.rs`), except the `batch` exit-5 case: manifests take `chapters` only from T057, so that case moves to T057.

### Implementation for User Story 1

- [X] T015 [US1] Write `core/cutlist/chapters.rs`: `ChapterSelect` (parse, union, empty means
  all) and `expand` (zero-point shift, skip codes, names, chapter-number index). Add
  `CutSource::Chapters { select }` in `core/request.rs`.
- [X] T016 [US1] `core/plan/cutsource.rs`:
  - expand `CutSource::Chapters` from `media.chapters` and `media.zero_point()`, and plan each
    entry through `plan_clip` with its name, index and origin;
  - turn skipped entries into `Severity::Info` issues carrying their skip code;
  - give a video without chapters a `NO_CHAPTERS` **warning**;
  - push a `CutListReport` for each chapter source.

  Done 2026-12-11. Skipped chapters are reported in `cut_lists[].skipped` (code and message), as contracts/json-output.md specifies, rather than as `Severity::Info` issues: `Severity` has no info level, and adding one would touch every issue consumer for no extra information.

  In `core/plan/mod.rs` `plan_with_targets`: if no job was planned and every chapter source
  reported `NO_CHAPTERS`, promote those warnings to errors.
- [X] T017 [US1] `cli/main.rs`:
  - add `--chapters` (a flag), `--chapters-select SEL` and `--chapters-title TITLE`
    (repeatable) to `ClipArgs`; each `--chapters*` implies `--chapters`;
  - add `chapters` to `-s`'s `required_unless_present_any`; make it conflict with
    `start`/`end`/`duration`/`list`;
  - add `exit::NO_CHAPTERS = 5`.

  `cli/commands/clip.rs` builds `CutSource::Chapters` for every input. In `execute()`, check
  `plan.no_chapters_only()` before the generic `INVALID_INPUT` return, and return 5 (`batch`
  shares `execute()`).
- [X] T018 [US1] `cli/render.rs`:
  - the dry-run text adds the origin column and a `skipped:` list per cut-list source
    (contracts/cli.md);
  - the JSON gets `cut_lists[]`;
  - every displayed title and name goes through `display_safe`.

  Update `docs/api/cli-reference.md`'s exit-code table with 5, including the Windows note.
- [X] T019 [US1] Make T012–T014 pass. Record the SC-003 time in `validation.md`.

  Done 2026-12-11. SC-003: 0.62 s (validation.md).
- [X] T020 [US1] Story review (constitution, Development Workflow):
  - run `senior-code-reviewer`, and `security-auditor` (the new ffprobe argv; chapter titles in
    file names and on the terminal), on this story's diff;
  - run the MinGW Windows check, and CI on Linux and Windows;
  - record the findings in `specs/006-cut-lists/progress.md`, and fix every high and medium
    finding before the next story starts.

**Checkpoint**: the MVP. `clip --chapters` works on its own; validate Story 1 before going on.

---

## Phase 4: User Story 2 - Timecode and frame numbers anywhere a time goes (Priority: P2)

**Goal**: timecode (NDF and DF) and `Nf` work in `-s/-e/-d`, clip lists and manifests (and, in
US5, the desktop). Accurate and smart cuts are frame-exact.

**Independent Test**: SC-001's matrix (every rate, MKV and MP4, accurate and smart) checks the
first and last frame of each output against the request. Story 2's scenarios 1–7 hold.

### Tests and fixtures for User Story 2 (write first)

- [X] T021 [P] [US2] Test first, then add the drop-frame arithmetic in
  `core/cutlist/timebase.rs`:
  - `Timecode::to_frame(nominal, drop)` and `frame_to_timecode(n, nominal, drop)`, following
    research R1's formulas;
  - unit tests with R1's vector table;
  - the SC-002 test `drop_frame_24h_table`, which for 29.97 and 59.94 round-trips every frame
    around every minute boundary over 24 h (`n−d..n+d`) and refuses every skipped label;
  - NDF at 24, 25, 30, 50 and 60;
  - a frame count at or above the nominal rate is refused.
- [X] T022 [P] [US2] Rate and timecode fixtures in `kit/fixtures.rs`:
  - `Tc2997Df`: 30000/1001 fps with `-timecode 01:00:00;00`, MP4, 75 s;
  - `Tc25Ndf`: 25 fps with `-timecode 01:00:00:00`, MKV, so the tag is the upper-case format
    tag;
  - `RateMatrix(rate, container)`: rates 24000/1001, 24, 25, 30000/1001, 30, 50, 60000/1001 and
    60, in MKV and MP4, 6 s each, with keyframes every 25 frames. Each frame carries its frame
    number as 16 binary luma bars across the top rows, drawn with `geq` from `N` (235 when the
    bit is set, 16 otherwise);
  - `kit::read_frame_numbers(path)`, which decodes the bars per frame through `crop` +
    `signalstats` with the threshold at mid-grey, so the marker survives a re-encode. Unit-test
    it on the fixtures themselves (frame k reads k).
- [X] T023 [P] [US2] Test first, then add `smart::keyframes::frame_times_until(tools, media, n,
  cancel)` in `core/smart/keyframes.rs`:
  - it reads packets in chunks from 0, only until `n + 1` presentation times are known (reusing
    `parse_packets` and the chunk loop), and returns them sorted;
  - it is cancellable;
  - test in `core-tests/smart_keyframes.rs` on `VfrMp4`: frame 0 is time 0, frame `k` matches
    `-show_entries packet=pts_time` sorted, and a cancel stops it within 2 s.
- [X] T024 [US2] Test first, then write `TimeBase` in `core/cutlist/timebase.rs` (data-model,
  research R1–R3). Needs T021 and T023.
  - `TimeBase::from_probe(&MediaInfo, Option<StartTimecode>)`. The rate is `r_frame_rate` when
    the stream is CFR, otherwise `avg_frame_rate`;
  - `resolve(&TimeRef, end: bool) -> Result<ResolvedTime, ResolveError>`;
  - for VFR frame numbers, a resolve that takes the times from `frame_times_until`.

  Unit tests:
  - frame 262 at 25/1 for `00:00:10:12`;
  - 1800 at 30000/1001 for `00:01:00;02`;
  - a start timecode of `01:00:00:00` gives `01:00:10:00` = 10 s, and an earlier time is an
    error;
  - DF at 25 fps is an error;
  - an invalid tag is an error only when a timecode is used;
  - an override `None` ignores the tag;
  - the 0.1% rate tolerance;
  - a duration in timecode doesn't subtract the start timecode;
  - `at` is rounded down to the microsecond.
- [X] T025 [P] [US2] `core-tests/cutlist_frames.rs`, the SC-001 matrix. For every
  `RateMatrix(rate, container)`:
  - cut `[2 s + 3 frames, 4 s + 7 frames)`, written as timecode and as `Nf`, in accurate and
    smart modes;
  - `read_frame_numbers` must give the requested first frame and end frame − 1;
  - fast mode starts on the keyframe at or before the requested frame (the existing rule);
  - `VfrMp4` with `Nf` uses the real frame times.

  Done 2026-12-11 (`core-tests/cutlist_frames.rs`). The frame reader passes frames through as decoded (`-fps_mode passthrough`); without it, raw-video output duplicated frames at timestamp gaps and looked like smart-cut duplicates. The R5 copy-only case runs on 29.97 MP4 and 25 fps MKV/MP4 (29.97 MKV falls back, see T029). The "MKV keyframe 1 ms early" case is moot for the same reason.

  Then the research R5 cases:
  - smart cut with `N` on a keyframe, at the start and at the end, gives copy-only parts and the
    same `copied_share` as the equal clock time;
  - an MKV keyframe stored 1 ms early doesn't move `k1`;
  - `requested` and the output name hold the exact frame time;
  - a clock time and an `Nf` that land on the same frame give the same frames.
- [X] T026 [P] [US2] `core-tests/cutlist_us2.rs`:
  - `Tc2997Df` `-s '01:01:00;02'` starts on frame 1800, and `'01:01:00;00'` is refused with the
    reason;
  - `Tc25Ndf` from `01:00:10:00` starts at 10 s (the MKV upper-case tag), and
    `--start-timecode none` makes `00:00:10:00` = 10 s;
  - `-d 150f` gives 150 frames;
  - an audio-only source with `10f` is refused before any time resolves, with the planner's
    existing "has no video stream" message (scenario 7);
  - a JSON and a CSV manifest with timecode cells resolve against each source's own rate, and
    the manifest's `start_timecode` is honoured (scenario 6).
- [X] T027 [P] [US2] `cli-tests/timecode.rs`:
  - `-s 00:00:10:12 -e 00:00:20:00 --dry-run --json` gives `written` and `frames {262, 500}`;
  - DF at 25 fps gives exit 3;
  - `-s 00:01:30.50` is still 90.5 s;
  - a clip-list line `00:00:01:00 00:00:02:00 tc` works;
  - `--start-timecode` with a bad value gives exit 2.

### Implementation for User Story 2

- [X] T028 [US2] `core/plan/cutsource.rs`:
  - build each source's `TimeBase` once, with `SourceRequest.start_timecode`;
  - resolve `TimeRef::Timecode` and `Frame`, fetching VFR frame times only when a `Frame` needs
    them;
  - map each `ResolveError` to an `INVALID_INPUT` issue with the clip's origin;
  - keep `written` and `frames` on `PlannedJob` (`core/plan/model.rs`), and add them to
    `cli/render.rs` `job_doc` (contracts/json-output.md).
- [X] T029 [US2] Frame-exact boundaries, following the revised research R5:
  - in `core/plan/planner.rs` `plan_clip`, apply the half-frame bias only to `input_seek`,
    `output_seek`, `trim` and the duration, for clips whose start or end came from a timecode or
    frame. `requested`, naming, `whole`, `expected_video` and the fit length keep the exact
    times;
  - in `core/smart/mod.rs` `check`, take a tolerance (half a frame for frame-referenced clips,
    otherwise today's `SLACK`), used in `k1`, `head`, `tail`, `frames_between` and `to_end`;
  - in `core/smart/args.rs`, apply the bias to the head and tail `Part.span` boundaries;
  - clock-time clips are byte-identical (T004).

  Done 2026-12-11 without code: T025's matrix measured 64 of 64 cases exact with no bias and no smart tolerance (research R5, "Measured"). The matrix guards it. One 004 limitation recorded in progress.md: 29.97 fps MKV smart-cuts in accurate mode (millisecond times read as VFR).
- [X] T030 [US2] Make the inputs and writers accept the new forms:
  - `core/input/cliplist.rs` parses its fields with `TimeRef::parse`/`EndRef::parse`; the
    decimal-comma rule is unchanged;
  - `manifest_json.rs` keeps string cells as `TimeRef` (numbers stay seconds) and adds
    `start_timecode` per video (`RawVideo` keeps `deny_unknown_fields`);
  - `manifest_csv.rs` handles timecode in time cells and adds a `start_timecode` column;
  - both writers write `TimeRef::written()`;
  - each parser gets table tests for the new forms, plus a write-and-read round trip.
- [X] T031 [US2] `cli/main.rs`: add `--start-timecode TC|none` on `clip`, `upscale` and `gif`.
  `cli/commands/clip.rs`, `upscale.rs` and `gif.rs` parse `-s/-e/-d` with `TimeRef`/`EndRef` and
  set `SourceRequest.start_timecode`. Document in the help that DF timecode must be quoted in a
  shell (`;`).

  Done 2026-12-11. `--start-timecode` is in `CommonArgs` (clip, upscale, gif); `upscale` cuts the whole video, so it has no time references for it to affect. `-s/-e/-d` parsing is shared (`commands::cli_range`).
- [X] T032 [US2] Make T021–T027 pass. Record the frame-matrix results in `validation.md`.

  Done 2026-12-11. Frame matrix: 64/64 (validation.md).
- [X] T033 [US2] Story review:
  - run `senior-code-reviewer` (with R5 and the smart tolerance as focus) and `security-auditor`
    (the packet-reading ffprobe calls and their cancellation);
  - run the MinGW Windows check, and CI on Linux and Windows;
  - record the findings in `progress.md`, and fix every high and medium finding.

  Done 2026-12-11 (`progress.md`, "US2 story review"): security (two mediums, three lows) and senior (one high, three mediums, four lows) all fixed or documented; one pre-existing high found while testing (MP4 timecode tracks failed every clip) fixed. Clippy, the MinGW check, 738 workspace + 35 desktop tests and 55 UI tests pass; CI runs after the push.

---

## Phase 5: User Story 3 - Import an editor's EDL (Priority: P3)

**Goal**: `--list cuts.edl` (or `--list-kind edl`) gives one clip per kept video event, frame
exact, named from `FROM CLIP NAME`, with transitions marked and the skipped events listed.

**Independent Test**: test EDLs (NDF, DF, dissolves, audio-only events, keys, `M2` lines,
generators, several sources, several inputs) give exactly the expected clips and skip codes.
Story 3's scenarios 1–6 hold.

### Tests for User Story 3 (write first)

- [X] T034 [P] [US3] Unit tests in `core/cutlist/edl.rs` (the parser only, with EDL text as
  strings):
  - 8- and 9-field lines; `FCM` changing in the middle of a file; CRLF and a BOM;
  - comments attached to the right event; `TITLE:`;
  - the dissolve sample from research R4: the outgoing line is skipped as
    `EDL_TRANSITION_OUTGOING`, and the incoming line is kept with `Transition { D, 10 }` and the
    name from `TO CLIP NAME`;
  - `W012` handled like `D`;
  - one case for each skip code;
  - the separator before the frames is ignored, and `FCM` decides;
  - only `frames < nominal` is checked, with a warning when the EDL's implied rate differs
    (23.976 timelines conformed to 24p);
  - malformed lines and timecodes reported with their line numbers, all in one pass;
  - not UTF-8 refused; a file over 16 MiB refused; huge numbers saturate and are refused;
  - 1,000 events parse in under 100 ms.
- [X] T035 [P] [US3] Unit tests for source matching (`edl::select_events`):
  - a single identity (all `AX`) with one input keeps every event;
  - with several inputs, a single identity applies only to the input whose name matches it;
    when none matches, the error suggests `--edl-source` (M7);
  - several identities keep only the events matching the file name or stem (case-insensitive,
    extension optional), and the rest are skipped as `EDL_OTHER_SOURCE`;
  - no match is an error that lists the identities;
  - `--edl-source` picks one;
  - the identity order is `FROM CLIP NAME`, then `FROM FILE`/`SOURCE FILE`, then the reel.
- [X] T036 [P] [US3] `core-tests/cutlist_us3.rs` (real media):
  - an NDF EDL with 4 cut events on a `RateMatrix(25, mkv)` source with start timecode
    `01:00:00:00` (`Tc25Ndf`) gives 4 clips. In accurate mode, each clip's first and last frames
    (`read_frame_numbers` where available, otherwise ffprobe) equal the event's source in and
    out − 1;
  - a DF EDL on `Tc2997Df` resolves as DF;
  - a DF EDL on a 25 fps source is refused before anything is planned;
  - an EDL whose events all fall outside the video is refused, and the message suggests
    `--start-timecode`;
  - FR-013: an EDL clip with `--upscale`, and one with `--mode smart`, plan without errors.

  Done 2026-12-11 (`core-tests/cutlist_us3.rs`, 7 tests). NDF is checked frame by frame on `RateMatrix(25, mkv)` with `--start-timecode 01:00:00:00` (Tc25Ndf has no frame bars); DF on `Bars2997Df` across a minute boundary. Also: two inputs each cutting their own events, and a single-source EDL that matches no input (refused with the `--edl-source` hint).
- [X] T037 [P] [US3] `cli-tests/edl.rs`:
  - `--list cuts.edl --dry-run` shows the events and `skipped:` lines with their codes;
  - `--json` gives `origin.kind == "edl_event"`, `transition` and the `cut_lists[0].skipped`
    codes;
  - `--edl-source` with a list that isn't an EDL gives exit 2;
  - a malformed EDL gives exit 3, listing every bad line;
  - FR-016: `clip a.mp4 b.mp4 --list cuts.edl`, where the EDL names both sources, cuts each
    video's own events and lists the others as `EDL_OTHER_SOURCE`.

### Implementation for User Story 3

- [X] T038 [US3] Write `core/cutlist/edl.rs`:
  - the line parser and the `FCM` state;
  - event assembly (comments, `M2`, transitions);
  - source identities and `select_events(entries, video_path, n_inputs, edl_source)`;
  - output a `CutList` of `CutEntry`s, with timecode `TimeRef`s (DF or NDF from `FCM`) and
    `Origin::EdlEvent`, plus the `SkippedEntry` list.

  Done 2026-12-11. `CutEntry` gained `identity` (the source identity) and `speed` (an `M2` speed, checked against the video's rate when planned); `CutList` gained `edl_source`. A clip name that is a file name loses its extension for the output name (`A001C003.mov` → `A001C003`).
- [X] T039 [US3] Wire EDLs into loading and planning:
  - in `core/cutlist/mod.rs`, `load(path, kind)` for `CutListKind::Edl`, through
    `input::read_capped` with the UTF-8 and BOM handling;
  - in `core/request.rs`, `CutSource::List(CutList)`;
  - in `core/plan/cutsource.rs`, expand `List` entries, applying source matching per source;
  - DF against a source without DF, and the "every event outside the video" check (with the
    `--start-timecode` hint), are source-level errors.

  Done 2026-12-11. `cutlist::load(path, kind, edl_source)`; `CutSource::List`; `plan_list` in `plan/cutsource.rs`. PlannedJob and the JSON gain `transition`. The "single source matching no input" refusal is checked after every source is planned (`plan/mod.rs`).
- [X] T040 [US3] `cli/main.rs`:
  - add `--list-kind` (a value enum, where `auto` recognises only `.edl` and `TITLE:`/`FCM:` at
    this stage) and `--edl-source`;
  - add their `requires`/`conflicts` entries (contracts/cli.md);
  - in `cli/commands/clip.rs`, load through `cutlist::load` instead of `cliplist::load`. The
    `clips` kind is still today's parser.

  Done 2026-12-11. `--list-kind auto|clips|edl` (youtube and losslesscut arrive with US4). clap drops `requires = "list"` when `-s/-e/-d` is given (they conflict with `--list`), so `clip.rs` also checks it (exit 2).
- [X] T041 [US3] Make T034–T037 pass.
- [X] T042 [US3] Story review:
  - run `senior-code-reviewer`, and `security-auditor` (the EDL parser against hostile input:
    huge numbers, saturation, the 16 MiB limit, display of names);
  - run the MinGW Windows check, and CI on Linux and Windows;
  - record the findings in `progress.md`, and fix every high and medium finding.
  - Done 2026-12-11: no high; security S3-M1/M2 and senior C3-M1–M6 fixed with tests; lows
    fixed except C3-L3 and C3-L6 (kept, reasons in `progress.md`). ffmpeg 6.1 MKV frame
    rounding found by CI and recorded ("ffmpeg 6.1 and MKV"); the CI run on Linux and Windows
    is checked after the push.

---

## Phase 6: User Story 4 - YouTube chapter text and LosslessCut lists (Priority: P4)

**Goal**: `--list-kind youtube` and LosslessCut CSV (`auto` by header, or named, including
`losslesscut-frames`) give one clip per line.

**Independent Test**: test files (quoted labels, empty ends, `undefined`, header rules, warnings
and refusals) give exactly the expected clips. Story 4's scenarios 1–4 hold.

### Tests for User Story 4 (write first)

- [X] T043 [P] [US4] Unit tests in `core/cutlist/youtube.rs`, using research R7's cases:
  - `0:00 Intro` / `1:30 Setup` / `12:05 Result` on a 20-minute video;
  - `00:00 - Intro`, `[0:00] Intro`, `1:02:03 | Q&A`, and the separators `–`, `—` and `:`;
  - `Intro 0:00` and `hello` refused with their line numbers;
  - times out of order refused;
  - the three warnings: first time not 0:00, fewer than 3 chapters, a chapter under 10 s;
  - blank lines skipped;
  - a start at or after the end of the video is an error;
  - SC-004: not UTF-8 refused with its line; a file over 16 MiB refused; every bad line reported
    in one pass.
- [X] T044 [P] [US4] Unit tests in `core/cutlist/losslesscut.rs`, using research R8's cases:
  - the header variants `Start`, `Start,End` and `Start,End,Name` (plus tag columns), and a first
    row that isn't a header;
  - `00:01:54.612` and `114.612`; an empty end and `undefined`; the quoted name `"a, ""b"""`;
  - a BOM and CRLF; tag columns ignored, with a note;
  - `abc,2` refused with its line number; an end not after its start refused; a header with no
    rows refused;
  - `losslesscut-frames`: `0,155` at 30 fps gives frames 0–155;
  - SC-004: not UTF-8 refused with its line; a file over 16 MiB refused; a row with a stray
    unquoted `"` refused with its line; every bad row reported in one pass.
- [X] T045 [P] [US4] Unit tests for `cutlist::detect_kind` in `core/cutlist/mod.rs`:
  - `.edl` → `edl`; `TITLE:` → `edl`; the LosslessCut header → `losslesscut`;
  - YouTube-looking text → `clips` (FR-011);
  - a CSV without a header → `clips`;
  - an empty file → `clips` (the clip-list parser reports the error, as today).
- [X] T046 [P] [US4] `cli-tests/lists.rs`:
  - `--list yt.txt --list-kind youtube --dry-run` gives 3 clips;
  - the same file without `--list-kind` gives exit 3 from the clip-list parser;
  - `--list llc.csv` picks `losslesscut` automatically;
  - `--list-kind losslesscut-frames` works;
  - `--list-kind` without `--list` gives exit 2.
- [X] T047 [P] [US4] `core-tests/cutlist_us4.rs` (real media): a YouTube file and a LosslessCut
  CSV on a 60 s fixture give outputs with the expected durations (±1 frame) and names.

### Implementation for User Story 4

- [X] T048 [US4] Write `core/cutlist/youtube.rs`, following research R7: the line grammar,
  filling `NextStart`, the last entry ending at `EndOfMedia`, warnings as `Severity::Warning`
  issues, and errors with line numbers.
- [X] T049 [US4] Write `core/cutlist/losslesscut.rs`, following research R8:
    - a strict RFC 4180 reader of its own, without trimming quoted names (planned as the `csv`
    crate with `flexible(true)`; changed because that crate keeps a stray `"`: research R8);
  - the header rule and `undefined`;
  - the frames variant, as `TimeRef::Frame`;
  - tag columns noted once.
- [X] T050 [US4] In `core/cutlist/mod.rs`, add `detect_kind` (research R9) and `load` for the
  kinds `youtube`, `losslesscut` and `losslesscut-frames`. The CLI's `--list-kind` gets every
  value.
- [X] T051 [US4] Make T043–T047 pass.
  - Done 2026-12-11. Changes from the plan: LosslessCut uses a strict RFC 4180 reader of its own
    (research R8, revised), and the CLI tests are in `crates/rmedia-cli/tests/lists.rs`; all of
    them also pass on ffmpeg 6.1.
- [X] T052 [US4] Story review:
  - run `senior-code-reviewer`, and `security-auditor` (the CSV and text parsers against hostile
    input);
  - run the MinGW Windows check, and CI on Linux and Windows;
  - record the findings in `progress.md`, and fix every high and medium finding.
  - Done 2026-12-11: no high; security S4-M1/M2 (memory on hostile files, also fixed in the
    EDL and clip-list readers) and senior C4-M1 fixed with tests; every low fixed. CI on Linux
    and Windows is checked after the push.

---

## Phase 7: User Story 5 - See the resolved list before cutting (Priority: P5)

**Goal**: every source shows the full resolved list in the dry run (text and JSON). Manifests
carry `chapters`, `cut_list` and `from`. The desktop app imports every kind as editable clip
rows, accepts timecode in its time fields, and gives the same clips as the CLI.

**Independent Test**: dry runs of every kind write nothing and list every clip and skipped entry.
The `bridge.rs` test shows that the CLI and the desktop give the same clips (SC-006).

### Tests for User Story 5 (write first)

- [X] T053 [P] [US5] `cli-tests/snapshots/`: insta snapshots of the dry-run text and JSON for
  chapters, timecode, EDL (with a dissolve and skipped events), YouTube and LosslessCut. Check
  that the dry run creates no files. These pin `written`, `frames`, `transition`, `origin`,
  `cut_lists[]` and `skipped`.
- [X] T054 [P] [US5] Manifest unit tests in `core/input/manifest_json.rs` and `manifest_csv.rs`
  (contracts/manifest.md):
  - `chapters: "all"` and `{numbers, titles}`;
  - `cut_list {path, kind, edl_source}`, with the path relative to the manifest;
  - `clips` together with `chapters` is an error with its `JsonPath`;
  - a CSV row with `chapters`/`cut_list` and also `start` is an error with its line;
  - clips with a `from` origin read and write unchanged;
  - `batch` runs a manifest with `chapters` and `cut_list` sources.
- [X] T055 [P] [US5] `apps/desktop/src-tauri/tests/bridge.rs`:
  - `cut_by_chapters` and `load_cut_list` (every kind) return explicit clips with `from`
    origins. Planned, they give the same starts, ends, names and order as the CLI's dry-run JSON
    for the same inputs (SC-006);
  - `load_manifest` expands a manifest that declares `chapters`/`cut_list`;
  - a manifest whose `cut_list.path` isn't allowed is refused without echoing the file's
    contents;
  - `export_manifest` followed by `load_manifest` gives the same queue;
  - `resolve_time` on `00:00:10:12` at 25 fps gives 10.48 s and frame 262;
  - `parse_time` still refuses timecode.
- [X] T056 [P] [US5] vitest in `apps/desktop/src/**/*.test.ts`:
  - the time field shows the resolved time for timecode;
  - the import dialog sends the chosen kind;
  - queue rows render the origin labels and the transition badge;
  - imported rows can be edited and reordered like other rows.

### Implementation for User Story 5

- [X] T057 [US5] Manifests, in `core/input/manifest_json.rs` and `manifest_csv.rs`:
  - add the fields and columns `chapters`, `cut_list`, `cut_list_kind`, `edl_source` and `from`;
  - make `clips`, `chapters` and `cut_list` mutually exclusive;
  - test (moved from T014): `batch` with a manifest whose `chapters` sources have no chapters exits 5;
  - resolve cut-list paths against the manifest's folder, and read them through
    `input::read_capped`;
  - have both writers write the new fields.

  `batch` uses these sources (FR-015, FR-016).
- [X] T058 [US5] Desktop commands, in `desk/ops/cutlist.rs` (new, re-exported from
  `desk/ops/mod.rs`) with `desk/commands.rs` and `desk/lib.rs`:
  - `resolve_time`, `chapters`, `load_cut_list` and `cut_by_chapters`
    (contracts/tauri-commands.md), each expanding through `cutlist::expand_for_source` into
    explicit clips with `from`;
  - `load_manifest` (`desk/ops/queue.rs`) expands declarative sources;
  - picked cut-list files join the allow-list as clip lists do, and a manifest's
    `cut_list.path` must pass `require_allowed` (`desk/ops/allowed.rs`);
  - regenerate the TS bindings.
- [X] T059 [US5] Desktop UI, in `ui/`:
  - `api.ts`: the new commands;
  - `manifest.ts`: `ClipEntry.from`;
  - `Sources.svelte`: **Cut by chapters…**, with a check box per chapter;
  - `Queue.svelte`: **Import cut list…**, with a kind picker, an EDL source chooser, and the
    origin label and transition badge on each row;
  - the time fields in `Player.svelte` and the queue editor call `resolve_time` when a source is
    selected, and show the resolved clock time.
- [X] T060 [US5] Make T053–T056 pass. Do a manual desktop check on Xvfb `:99` (quickstart,
  SC-006) and record the steps and results in `validation.md`.
- [X] T061 [US5] Story review:
  - run `senior-code-reviewer`, and `security-auditor` (manifest `cut_list.path` handling, the
    desktop allow-list, file contents in error messages);
  - run the MinGW Windows check, and CI on Linux and Windows;
  - record the findings in `progress.md`, and fix every high and medium finding.
  - Done 2026-12-11: senior C5-H1/H2 and M1–M4, security S5-M1/M2 fixed with tests; lows
    fixed or kept with reasons (`progress.md` › US5). Notes: `expand_for_source` became
    `cutlist::expand::expand` (whole requests through the real planner); `Player.svelte` has no
    time text fields, so the queue editor resolves times; dry-run warnings print their origin;
    expanded chapters take `{index}` from the row position (contract). MinGW check passed; CI
    runs on the push.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T062 [P] Docs, following the docs-agent standards in `~/.claude/docs-agent`:
  - `docs/user/cli-guide.md`: add timecode and `Nf` to the "Write Times" table, with the shell
    quoting of `;`, and a new section "Cut by chapters or a cut list";
  - `docs/api/cli-reference.md`: the new flags, and exit 5;
  - `docs/api/file-formats.md`: YouTube, EDL and LosslessCut, from
    contracts/cut-list-formats.md;
  - `docs/api/json-output.md`: `origin`, `written`, `frames`, `transition` and `cut_lists`;
  - `docs/api/desktop-ipc.md`: the four commands;
  - `docs/user/desktop-guide.md`: chapters, import, and the time fields;
  - `docs/user/troubleshooting.md`: no chapters, DF errors, EDLs with an offset start timecode;
  - `docs/releases/0.6.0-dev.md`;
  - the feature list in `README.md` and `docs/README.md`;
  - 006 progress in `docs/roadmap.md`.
- [X] T063 [P] Run quickstart.md end to end on Linux, and the Windows checks through CI and the
  MinGW check. Record the results in `specs/006-cut-lists/checklists/validation.md`.
- [X] T064 Final review of the whole feature (each story has already had its own review):
  - `senior-code-reviewer`: architecture against the constitution, the FR-005 guarantee across
    all stories, `plan/cutsource.rs`'s complexity;
  - `security-auditor`: the whole parser surface and the desktop allow-list end to end.

  Record the findings in `progress.md`, and fix every high and medium finding.
- [X] T065 Release prep for 0.6.0:
  - set the version to 0.6.0 in root `Cargo.toml`, `apps/desktop/src-tauri/Cargo.toml`,
    `apps/desktop/package.json` (and its lock) and `tauri.conf.json`;
  - finalise `docs/releases/0.6.0.md`;
  - write the owner runbook `docs/operations/cut-lists-owner-checks.md` for SC-007: Resolve and
    Premiere EDLs (NDF and DF) and a current LosslessCut CSV, compared frame by frame;
  - update `CLAUDE.md`, the roadmap and the handoff.

  The tag waits for SC-007 and the Windows desktop smoke test (roadmap).

---

## Dependencies & Execution Order

- **Phase 1 → Phase 2 → US1** (the MVP). Within Phase 2:
  - T004 comes first;
  - T005, T006 and T007 can run in parallel;
  - then T008 → T009 → T010 in order (the refactor steps; T004 is checked after each);
  - T011 after T010, because both edit `model.rs` and the bindings.
- **US1** needs only Phase 2: chapters resolve straight to `Ts`.
- **US2** needs Phase 2. In US2:
  - T021, T022 and T023 can run in parallel;
  - T024 needs T021 and T023.
- **US3 and US4** need US2, because EDL and frames lists use timecode and `Nf` resolution and
  the frame-exact boundaries.
  - US3 and US4 can otherwise run in parallel.
  - Serialise the tasks that edit the same files: T040 and T050 both edit `cli/main.rs` and
    `cutlist/mod.rs`.
  - Serialise every task that edits `plan/cutsource.rs`: T016, T028 and T039.
- **US5** needs US1–US4, because the dry-run snapshots and manifests cover every kind.
- **Phase 8** comes last.

Within a story: tests (they fail) → core parser or expansion → `cutsource.rs` → CLI → tests pass
→ review.

## Parallel Examples

- **Phase 2:** T005, T006 and T007 together.
- **US1:** T012, T013 and T014 together; then T015 → T016 → T017 → T018.
- **US2:** T021, T022 and T023 together; then T024; then T025, T026 and T027 together; then T028
  → T029, with T030 and T031 alongside T029.
- **US3:** T034–T037 together. **US4:** T043–T047 together.
- **US5:** T053–T056 together; T057 and T058 in parallel; then T059.

## Implementation Strategy

1. **MVP first:** Phases 1–3 give `clip --chapters`, which is useful on its own. Stop and
   validate Story 1 and SC-003, with T004's guard green.
2. **Then:**
   - US2 makes every time frame-exact (SC-001, SC-002);
   - US3 and US4 add the file formats;
   - US5 makes everything visible and brings it to manifests and the desktop (SC-006).
3. Each story ends with:
   - its own tests green;
   - the workspace and desktop suites green;
   - T004's snapshots unchanged;
   - the MinGW Windows check clean;
   - its review recorded.
4. SC-007 (real editor exports) is an owner check after T065. Any difference from research R4 is
   fixed before the 0.6.0 tag.
