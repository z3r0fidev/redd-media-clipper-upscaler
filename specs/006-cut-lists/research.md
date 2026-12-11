# Research: Cut Lists From Timecode, Chapters and EDL

**Feature**: 006-cut-lists | **Date**: 2026-12-10 | **Spec**: [spec.md](./spec.md)

Phase 0 of the plan. It resolves the spec's planning-time checks (FR-010, the `[verify]` items
of `research/01` §2 and §3.2) and the technical unknowns.

**Evidence levels.** [V] means checked here: the source code was read, or the step was run with
the bundled `rmedia-ffmpeg`/`rmedia-ffprobe` n9.0.2. [S] means from a fetched source.
UNCONFIRMED means it still needs a real file: those items are covered by owner check SC-007.

Sources:
- LosslessCut v3.70.2 (2026-10-28), `master` at 717376c (2026-12-10):
  `src/renderer/src/edlFormats.ts`, `cmx3600.ts`, `edlStore.ts`, `edlFormats.test.ts`
  ([repo](https://github.com/mifi/lossless-cut)).
- The OpenTimelineIO CMX3600 adapter and its sample EDLs
  ([repo](https://github.com/OpenTimelineIO/otio-cmx3600-adapter)).
- YouTube Help, "Video Chapters" ([answer 9884579](https://support.google.com/youtube/answer/9884579),
  fetched 2026-12-10).
- The [mpv manual](https://mpv.io/manual/master/) and the
  [mkvmerge documentation](https://mkvtoolnix.download/doc/mkvmerge.html).

---

## R1. Timecode grammar and drop-frame arithmetic (FR-001 to FR-005)

**Decision**
- Non-drop-frame (NDF) timecode is `HH:MM:SS:FF`: exactly four fields, the last one after `:`.
- Drop-frame (DF) timecode is `HH:MM:SS;FF`: the same, with `;` before the frames. `;` is the
  only DF mark (Clarification 2).
- Three-field clock times, and anything with a decimal point or comma, keep today's meaning.
- Hours are 0–23, and minutes and seconds 0–59. The frames are checked at resolve time.
- Timecode counts **nominal** frames per second:
  - 24 for 24000/1001 and 24;
  - 30 for 30000/1001 and 30;
  - 60 for 60000/1001 and 60;
  - 25 and 50 as written.

  This is correct under the standard: NDF timecode at 29.97 drifts from clock time.
- DF timecode is allowed only for 30000/1001 (2 frame labels dropped per minute) and 60000/1001
  (4 dropped). With `d` = 2 or 4 and `nom` = 30 or 60:
  - timecode to frame: `n = (3600·H + 60·M + S)·nom + F − d·(TM − TM/10)`, where `TM = 60·H + M`;
  - frame to timecode, for display:
    - `D = n / fp10`, `r = n % fp10`, with `fp10 = nom·600 − 9d`;
    - `n' = n + 9d·D + (r ≥ d ? d·((r − d)/fpm) : 0)`, with `fpm = nom·60 − d`;
    - `n'` is then split at `nom`.
  - A label with `S = 0`, `F < d` and `M % 10 ≠ 0` doesn't exist and is refused.
- The rate is classified from the probe's rational, never from a float. A rate within 0.1% of
  30000/1001 or 60000/1001 counts as that rate, which covers containers that store 29.97 as a
  rounded time base.

**Test vectors** [V, computed independently twice]

| Rate | Timecode | Frame |
|---|---|---|
| 29.97 | `00:00:59;29` | 1799 |
| 29.97 | `00:01:00;02` | 1800 |
| 29.97 | `00:01:00;04` | 1802 |
| 29.97 | `00:09:59;29` | 17981 |
| 29.97 | `00:10:00;00` | 17982 |
| 29.97 | `01:00:00;00` | 107892 |
| 59.94 | `00:01:00;04` | 3600 |
| 59.94 | `00:10:00;00` | 35964 |
| 59.94 | `01:00:00;00` | 215784 |
| 25 | `00:00:10:12` | 262 (spec Story 2, scenario 1) |

SC-002's table is generated: every minute boundary over 24 h, at both DF rates, round-tripped
frame → timecode → frame, and every skipped label refused.

**Alternatives considered**
- `.` as a DF mark, as ffmpeg normalises it [V: `-timecode 01:00:00.00` at 29.97 is written as
  `;00`]. Rejected by Clarification 2.
- Float rates. Rejected: 29.97 ≠ 30000/1001 gives drift over an hour.

## R2. Where the start timecode comes from

**Decision.** Read the first `timecode` tag found, matching the key without regard to case:
1. the video stream's tags;
2. the format tags (MKV writes `TIMECODE` in upper case here [V]);
3. a data stream with `codec_tag_string = tmcd` [V on MP4/MOV].

Then:
- Without a tag, the start is `00:00:00:00`.
- A tag that doesn't parse, or that is DF on a rate without DF, is an error, but only when a
  timecode is used (spec edge case).
- **rmedia validates the tag itself.** ffmpeg silently "corrects" an invalid DF tag
  (`00:01:00;00` becomes `00:00:59;28` [V]).
- A new `--start-timecode TC|none` option overrides the tag for one run. It exists for files
  whose tag is missing or wrong, and for EDLs made against a different start (R4).

**Alternatives considered.** Using ffmpeg's `-timecode` handling. Rejected: rmedia never needs
ffmpeg to interpret timecode, because it cuts by time.

## R3. Frame numbers (FR-001, FR-004)

**Decision.** A frame number is written as an integer followed by `f`: `1234f`. It is 0-based,
so `0f` is the first frame. A duration can use the same form: `-d 150f`, `+150f`.

Why this form:
- It follows the unit style rmedia already has (`500ms`, `3.5s`).
- It can't collide with today's grammar, because no form ends in `f`.

These are refused:
- `12.5f`, `-5f`, `f12`;
- mixing with units, as in `1h2f`;
- any frame number on an audio-only source.

Resolving a frame number:
- **Constant frame rate:** `n · den / num`.
- **Variable frame rate:** the `n`-th presentation time, read with smart cut's packet index
  (`smart::keyframes`, `keep_packets`) up to frame `n` only. It is chunked and cancellable (spec
  edge case), and the dry run says the real frame times were used.
- **VFR timecode** uses the nominal rate (spec edge case). It is not refused, as one suggestion
  had it: the spec decides.

**Alternatives considered**
- `#1234`: an unquoted `#` starts a shell comment, and in mpv `#2` means chapter 2.
- `f1234`: reads like a word.
- `frame:1234`: clashes with the `:` of clock times.
- mkvmerge's 1-based `frames:` [S]: rmedia's time 0 is the first frame, so it counts from 0.

## R4. CMX3600 EDL (FR-008, FR-009)

**Layout** [V, from the OTIO samples and parser]. An event line has whitespace-separated
fields, `event reel channel transition [dur] srcIn srcOut recIn recOut`: 8 fields, or 9 when
the transition is `D` or `W###` followed by a duration. LosslessCut's parser assumes 8 fields
and misreads dissolves, so rmedia has its own parser.

A dissolve is written as two lines with the same event number:
- a zero-length outgoing `C` line (its source in equals its source out);
- the `D nnn` incoming line.

Comments that start with `*` attach to the event before them: `* FROM CLIP NAME:`,
`* TO CLIP NAME:`, `* FROM CLIP:`, `* FROM FILE:`, `* SOURCE FILE:` and `M2`. `FCM:` can appear
before any event and applies to the events after it [V, OTIO].

**Decision: parsing**
1. Strip a BOM, accept CRLF, and refuse text that isn't UTF-8 (spec edge case). `TITLE:` is kept
   for the dry run. `FCM: DROP FRAME` or `FCM: NON-DROP FRAME` sets the mode for the events
   after it. Unknown lines (`SPLIT`, `LOC`, `ASC_*`, `AUD`) are ignored. Event fields that don't
   parse are errors with the line number.
2. Inside an EDL, the separator before the frames is ignored (`:`, `;` or `.`). The `FCM` line in
   force decides DF or NDF.
   - Clarification 2 governs what users type; inside an EDL the standard's header is the
     authority.
   - How Resolve and Premiere write DF timecode is UNCONFIRMED (SC-007).
   - An EDL in DF for a source whose rate has no DF is refused before anything is cut (Story 3,
     scenario 4).
3. Source in and source out are **absolute source timecode**. They are resolved exactly like
   typed timecode: the file's start timecode is subtracted (R2), and a result before 0 is an
   error.
   - If every video event lands before 0 or after the end, the error says so and suggests
     `--start-timecode`. Editors assign `01:00:00:00` to files without timecode.
   - The out point is exclusive, as CMX3600 defines it.
4. Clips are cut over each event's source in–out range; the record times are ignored (no
   timeline is rebuilt). A `D`/`W` incoming line is cut over its full source range, and the dry
   run marks it as a transition (Clarification 3).
5. The name comes from `* FROM CLIP NAME:`. Without one, it is `event 007`. Either way it goes
   through the usual sanitiser.

**Decision: which events belong to the named video (FR-009, Clarification 1).** Editors often
write placeholder reels (`AX`), so matching on reel name alone would skip everything. The rule:
- Each video event gets a **source identity**: its `FROM CLIP NAME`, otherwise its
  `FROM FILE`/`SOURCE FILE` file name, otherwise its reel.
- If all kept video events share **one** identity, every one applies to the named video. This is
  the usual case: an EDL exported from a timeline of one clip. With **several inputs** (a folder,
  `--scan`), a single identity applies only to the input whose file name or stem it matches.
  Otherwise the same events would be cut from every video. When no input matches, the import is
  refused and the message suggests `--edl-source` (senior review M7).
- If there are **several**, only the events whose identity matches the video's file name or
  stem are kept (case-insensitive, extension optional). The others are skipped with
  `EDL_OTHER_SOURCE`.
- If no identity matches, the import is refused, listing the identities found.
  `--edl-source NAME` names the identity to keep (also in manifests as `edl_source`).

**Skip codes** (listed in the dry run with the event number; never errors)

| Code | Case |
|---|---|
| `EDL_AUDIO_ONLY` | The channel has no video: `A`, `A2`, `AA`, `A1/A2`… `V`, `B` and `A*/V` are video events |
| `EDL_TRANSITION_OUTGOING` | The zero-length outgoing line of a dissolve or wipe |
| `EDL_ZERO_LENGTH` | Any other event with source in = source out |
| `EDL_KEY` | `K`, `KB`, `KO` |
| `EDL_SPEED_CHANGE` | An event with an `M2` line whose speed isn't the source rate (a retime, not a range of the source) |
| `EDL_GENERATOR` | Reels `BL`, `BLACK`, `BARS` |
| `EDL_OTHER_SOURCE` | Clarification 1, rule above |

**Alternatives considered**
- Matching on reel name only. Rejected: it gives empty results for typical Premiere EDLs.
- An `--edl-all-events` switch. Not needed, because the single-identity rule covers it.
- Taking the incoming clip after the transition. Rejected by Clarification 3.

UNCONFIRMED until SC-007: how Resolve and Premiere fill reels, `FROM CLIP NAME` and DF
separators. Fixture EDLs follow the OTIO samples. Real exports are checked by the owner.

## R5. Frame-exact cut boundaries

The spec requires that a timecode or frame resolves to the exact start of that frame (FR-002).
Two facts make that subtle:
- `Ts` holds microseconds, and `n · 1001 / 30000` s isn't a whole microsecond.
- Containers round timestamps to their time base: MKV uses 1 ms [V], MP4 often 1/90000 or
  1/timescale.

So a frame's stored time can sit just below its exact time. A boundary placed exactly at the
frame start can drop frame `n` if the boundary rounds up, or keep frame `n − 1` if the stored
time rounds down.

**Decision** (revised 2026-12-10 after the senior design review)
- The resolved `Ts` is the exact frame start, rounded down to the microsecond. Everything that
  *decides* or *shows* uses this exact value: `clip.start` and `end`, `requested`, naming,
  `whole`, `expected_video`, the fit length, and smart cut's `Range`.
- The half-frame bias is applied **only where ffmpeg-facing fields are built**: `input_seek`,
  `output_seek`, `trim` and the duration in `plan_clip` for accurate mode (and so for
  `--upscale`, `--gif` and `--fit`, which cut as accurate). It is also applied in smart cut's
  head and tail `Part.span`, which `smart/args.rs` turns into `-ss` and `trim`. Each boundary is
  set half a frame before the frame's time, so frames `n` to `m − 1` are selected whatever the
  container's rounding.
- Smart cut's decisions keep the exact times. For frame-referenced clips, `smart::check` takes a
  tolerance of half a frame in place of its 2 µs `SLACK`, used for `k1`, `head`, `tail`,
  `frames_between` and `to_end`. A cut on a keyframe therefore stays copy-only, and an MKV
  keyframe stored 1 ms early doesn't move `k1` to the next keyframe.
- This only applies to clips whose start or end came from a timecode or frame number, so clock
  times are untouched (FR-005). Fast mode keeps its keyframe rule (SC-001).

Shifting `requested` itself was rejected. A start half a frame before keyframe `k` leaves smart
cut a head of zero frames (`NoFullGop`), so the job falls back to accurate mode. It also shows
the wrong times in the dry run (FR-017).

**Tests**
- SC-001's matrix checks the first and last frame of each output. It covers MKV (1 ms) and MP4
  sources at every rate, in accurate and smart modes, by decoding the frame number from luma
  bars (T008).
- Smart cut from frame `N` on a keyframe (start and end): the parts are copy-only, and
  `copied_share` is the same as for the equal clock time.
- An MKV keyframe stored 1 ms early: `k1` is still that keyframe.
- `requested` and the output name show the exact frame time.
- A clock time and a frame reference that land on the same frame give the same frames.

**Measured 2026-12-11 (T025, T029): the bias isn't needed.** With each frame resolved to its
exact start, rounded down to the microsecond, and no bias anywhere, SC-001's matrix gives the
requested frames in all 64 cases: 8 rates (23.976 to 60) in MKV and MP4, accurate and smart, by
timecode and by `Nf`. So the bias and the smart tolerance were not added; `requested`, the
ffmpeg-facing fields and smart cut all use the exact time, as clock times do. The matrix
(`core-tests/cutlist_frames.rs`) guards this: if an engine or container change ever breaks it,
the bias is the fix to reach for. One 004 limitation shows up on the way: 29.97 fps MKV stores
millisecond times that alternate 33 and 34 ms, so smart cut reads it as variable frame rate and
cuts in accurate mode (still frame-exact).

**Alternatives considered**
- Rounding to the nearest millisecond. Rejected by FR-002.
- Seeking by frame with `select=gte(n,N)`. Rejected: it decodes from the start of the file and
  doesn't fit 004's smart cut.

## R6. Embedded chapters (FR-006)

**Evidence** [V, ffprobe n9.0.2]
- `ffprobe -show_chapters -of json` returns `chapters[]` with `id`, `time_base`, `start`, `end`
  (integers in time-base units), `start_time`, `end_time` (strings) and `tags.title`. With no
  chapters the list is `[]`.
- MKV `id`s are UIDs (not contiguous), so they are never used as numbers. MP4 time bases follow
  the track (seen: 1/44100 and 1/1000).
- Unicode titles round-trip unchanged.
- The MKV muxer drops a chapter that starts at the same time as the one before it. The MP4 muxer
  trims an overlapping chapter's end to the next start.
- Both MP4 chapter forms (Nero `chpl` and QuickTime chapter tracks) are read by the demuxer;
  only one was tested (UNCONFIRMED).

**Decision**
- Chapters are read with `-show_chapters` added to the existing probe call: one ffprobe process,
  not two.
- `MediaInfo.chapters: Vec<Chapter { number, start, end, title }>` uses 1-based numbers in file
  order, and times from the integer pair and `time_base` (exact).
- Chapter times are on the container timeline, so they are shifted to user time:
  `chapter − zero_point`, clamped at 0. `zero_point` is the first video frame, and is non-zero in
  MP4s with B-frames or edit lists, MPEG-TS and some MKVs (senior review M1).
- One clip per chapter. Chapters with `end ≤ start` are skipped as `EMPTY_CHAPTER`. An end past
  the duration is clamped with a warning, as for clip lists. Overlaps are kept, and the dry run
  notes them.
- The name is the title (the tag key matched without regard to case), otherwise `Chapter 07`.
- Selection: `--chapters` (a flag) means all. `--chapters-select 2,4-6` selects numbers, and
  `--chapters-title TEXT` (repeatable, exact, case-insensitive) selects titles; either one
  implies `--chapters`. A selection that matches nothing is an error. An optional value on
  `--chapters` itself was rejected: it would take the input file as its value
  (`--chapters talk.mkv`), because `INPUT` is a variadic positional (senior review M4).
- `{index}` in names is the chapter number, so `--chapters-select 2,4` gives `_002_` and
  `_004_`. Other cut lists keep the running index.
- Chapter titles and EDL names have control characters and ANSI escapes removed when they are
  displayed (dry run, JSON messages), as well as when they are sanitised for file names (senior
  review M8).
- **No chapters** (Story 1, scenario 3): the issue code `NO_CHAPTERS`, raised per source as a
  **warning**, so one video without chapters never cancels a folder run (`plan.has_errors()`
  stops every job; senior review H2).
  - At the end of planning, if no job was planned and every chapter source reported
    `NO_CHAPTERS`, the warnings are promoted to errors. `Plan::no_chapters_only()`, which sits
    next to `engine_errors_only()`, makes `execute()` return the new exit code **5** (the
    distinct code the spec asks for). `batch` shares `execute()`.
  - With several videos where some have chapters, the others are reported and skipped (Story 1,
    scenario 5), and the exit code follows the run.
  - On Windows, 5 is also `ERROR_ACCESS_DENIED`. That doesn't matter to scripts; it is
    documented.

**Fixtures.** testkit writes an `;FFMETADATA1` file from a Rust string and muxes it with
`-map_chapters` (T007: `Fixture::metadata`, part of the fixture's hash). It gives 5 chapters of
2 s with the titles `Intro \= café` (read back as `Intro = café`), `日本語 / slash: "q"`,
`Émoji 🎬` (with an ANSI escape), `a/b:c*?` and `Outro`, in both MKV and MP4. No two chapters
start at the same time.

**Verified 2026-12-10 (T006/T007, FFmpeg n9.0.2):** Matroska chapters come back on a
`1/1000000000` time base and MP4 chapters on the audio's (`1/44100`), both exact. Matroska
writes the timecode as the container's upper-case `TIMECODE`; MP4 puts `timecode` on the video
stream and on a `tmcd` data stream. **An MP4 chapter track always starts at 0:** a first chapter
written at 1 s comes back at 0, so a source's first chapter can begin before its first video
frame (the zero-point shift then clamps it to 0).

## R7. YouTube chapter text (FR-007)

**Evidence** [S, YouTube Help]. YouTube requires the first timestamp at 00:00, at least three
timestamps, in ascending order, and chapters of at least 10 s. No other format rules are
published. LosslessCut [V] accepts a time followed by whitespace or `-` and a title, and drops
other lines silently.

**Decision**
- A line is: optional `(` or `[`, a time `[H:]M:SS` (also `H:MM:SS`, and a fraction is
  allowed), an optional closing bracket, a separator made of whitespace and any of `-`, `–`, `—`,
  `:`, `|`, then the title.
- Blank lines are skipped.
- **Refused**, with the line number (FR-012):
  - a non-blank line without a leading time, including title-first lines such as `Intro 0:00`;
  - times that aren't strictly increasing.
- **Warnings only**, because rmedia cuts and doesn't upload:
  - a first time that isn't 0:00;
  - fewer than 3 chapters;
  - chapters shorter than 10 s.
- Each chapter ends at the next start. The last one ends at the end of the video.
- A start at or after the end of the video is an error for that line.
- YouTube text is never guessed (FR-011): it's used only with `--list-kind youtube`.

## R8. LosslessCut CSV (FR-010)

**Evidence** [V, LosslessCut source]
- **Export.**
  - Every CSV export writes the header `Start,End,Name`, followed by tag columns.
  - The delimiter is `,`, lines end with `\n`, and there is no BOM.
  - Quoting follows RFC 4180: a field is quoted only when needed, and `"` is doubled.
- **Three variants**, chosen in LosslessCut's menu and not marked in the file:
  - seconds (`114.612`, `5.166666666666667`);
  - "human" (`00:01:54.612`);
  - frames (integers, 0-based).
- **Empty end.** The human and frames exports leave the end empty. The seconds export may write
  the literal `undefined` (from `String(undefined)`, UNCONFIRMED).
- **Import.** LosslessCut skips the header only when it is exactly `Start[,End[,Name]]`. It
  accepts 1–N columns and treats extra columns as tags.

**Decision**
- Kind `losslesscut`: `start,end,name[,tags…]` with RFC 4180 quoting, a BOM and CRLF accepted,
  and the header skipped by LosslessCut's own rule.
  - Times use rmedia's time grammar, which covers both seconds and the human form. No lenient
    prefix or suffix is accepted, unlike LosslessCut.
  - An empty end, or `undefined`, means the end of the video.
  - Tag columns are ignored, and the dry run says so once.
  - A file with a header and no rows is refused.
- Kind `losslesscut-frames`: the same layout, with integer frame numbers resolved as R3. It
  can't be told apart from seconds by its content (`0,5` is valid either way), so it is never
  guessed.
- Auto-detection (FR-011): a first row equal to LosslessCut's header means `losslesscut`.
  - Clip lists can't start with `Start,`, because that isn't a time, so this is unambiguous.
  - A CSV without the header is read as a clip list, which accepts `start,end,name` lines anyway
    (no quotes).
- TSV isn't accepted: LosslessCut can't import it either.
- **Revised in implementation (2026-12-11).** The reader is a small strict RFC 4180 parser in
  `cutlist/losslesscut.rs`, not the `csv` crate: the crate keeps a stray `"` inside an unquoted
  field, and SC-004 requires refusing such a row with its line. Every malformed row is reported
  and reading goes on at the next line; an unclosed quote ends the file.

## R9. How the user names the kind (FR-011, FR-016)

**Decision.** `--chapters` is a flag; the selection uses `--chapters-select` and
`--chapters-title` (R6). Keep today's `--list FILE` and add `--list-kind auto|clips|youtube|edl|losslesscut|losslesscut-frames`,
default `auto`. `auto` recognises only unambiguous signs:
- an `.edl` extension, or `TITLE:`/`FCM:` as the first non-blank line, means `edl`;
- LosslessCut's header means `losslesscut`;
- anything else is a clip list, as today (FR-011, FR-020).
- **Revised in US3 (senior review C3-M5, 2026-12-11).** An extension decides first; otherwise
  only the first 4 KiB is read. A first line shaped like an EDL event line (a number, then four
  timecodes as its last fields) is also `edl`: no clip-list line has eight or more fields ending
  in four `HH:MM:SS:FF` values with a numeric first field. YouTube text is still never guessed.

`--chapters` is a separate flag, because it needs no file. `--list` and `--chapters` can't be
used together (usage error, exit 2). Manifests get the same choices per source (contracts).

**Alternatives considered**
- A new `rmedia import` command. Rejected: the import would have to repeat every clip option
  (`--upscale`, `--gif`, `--fit`, `--mode`), and FR-013 wants the existing pipeline.
- Guessing YouTube text. Rejected by FR-011.

## R10. Integration point in the core

**Decision.** `SourceRequest.clips` becomes `cuts: CutSource` (data-model). Cut lists are
parsed and checked when they are read, before the engine runs, as clip lists are today.
`Planner::plan_source` already probes each source before planning its clips, and it now:
1. builds a `TimeBase` from the probe;
2. expands `Chapters` and `List` into entries;
3. resolves every `TimeRef`, reading VFR frame indexes only when a frame number needs them;
4. lists skipped entries as `Severity::Info` issues with their skip code;
5. hands today's `ClipRequest` (with `Ts`) to `plan_clip`, unchanged.

A source whose cuts are all clock times skips steps 1–3, so its plan is byte-identical
(FR-005, FR-020, SC-005).

Where the code goes (senior review M6, H3, H4):
- Expansion, `TimeBase` resolution and skip reporting live in a new `plan/cutsource.rs`, so
  `planner.rs` (1,161 lines) doesn't grow.
- `SourceRequest` gains `start_timecode: Option<StartTimecode>`, which `--start-timecode` and the
  manifest's `start_timecode` both set.
- `BatchRequest::resolved()` yields the source's options once for `Chapters` and `List`
  sources, so tier checks and `batch`'s `--upscale` checks still see them.
- The manifest writers (`manifest_json::write`, the CSV writer) learn `TimeRef::written()`.

**Desktop: expand when importing (senior review H5).** The desktop queue is made of clip rows
that the user edits and reorders. So the desktop expands each import into explicit clips straight
away, through core:
- `load_cut_list` and `cut_by_chapters` probe each source and call
  `cutlist::expand_for_source`;
- `load_manifest` does the same for manifests that declare `chapters` or `cut_list`.

Each clip carries an informational `from` object (its `Origin`) that manifests read and write
(`RawClip.from`), so queue rows show origins and transitions and a manifest the desktop writes
reads back unchanged (FR-015). The declarative `chapters`/`cut_list` forms are for CLI manifests.
`parse_time` keeps its signature, and `resolve_time(text, path)` handles timecode in the time
fields. The CLI and the desktop expand through the same core function, so they give the same
clips (SC-006).

## R11. Dependencies

**Decision.** No new crates:
- **CSV:** the `csv` crate is already a workspace dependency of `rmedia-core` (used by
  `manifest_csv` [V]). It handles RFC 4180 quoting for LosslessCut files.
- **EDL, YouTube, timecode:** hand-written parsers (small grammars, table-tested).
- **Engine:** no new tools. `ffprobe -show_chapters` is in every supported FFmpeg (≥ 6.1).

## R12. CI state when planning (not a design input)

On 2026-12-10, `main` was red after scheduled run 47899021573: `cargo-deny` failed on
RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (serde_json 1.0.154), and then on yanked serde 1.0.229.

Both lockfiles were updated (serde_json 1.0.157, serde 1.0.230) before 006 work starts, so the
006 commits land on a green base.
