# Data Model: Cut Lists From Timecode, Chapters and EDL

**Feature**: 006-cut-lists | **Date**: 2026-12-10 | **Spec**: [spec.md](./spec.md) |
**Research**: [research.md](./research.md)

Every type below lives in `rmedia-core` (constitution I). The CLI and the desktop app build
requests and show results; they never resolve a time or parse a cut list themselves.

## Overview

```text
 text the user wrote ──► TimeRef / EndRef            (parsed early, no source needed)
 cut-list file       ──► CutList { entries, skipped } (parsed early, checked completely)
 --chapters          ──► CutSource::Chapters          (expanded after the probe)
                               │
                  SourceRequest.cuts: CutSource
                               │  plan_source: probe once, then
                               ▼
                    TimeBase (frame rate, start timecode, zero point, frame index)
                               │  resolve every entry
                               ▼
               ResolvedClip = today's clip (start, end: Ts) + Origin
                               │
                               ▼
            the existing planner (modes, --upscale, --gif, --fit, naming, verify)
```

The rule that keeps FR-005 and FR-020 safe: **text that parses today parses to the same
`TimeRef::Clock(Ts)` value**, and a source whose cuts are `CutSource::Clips` with only clock times
goes through the planner exactly as before.

## TimeRef (`time.rs`, extended)

How a position was written. Parsed without the source; resolved against one source.

| Variant | Written as | Resolves to |
|---|---|---|
| `Clock(Ts)` | everything valid today: `90`, `90.5`, `1:30`, `00:01:30.500`, `00:01:30,500`, `1h2m3.5s`, `500ms` | itself (unchanged, FR-005) |
| `Timecode(Timecode)` | `HH:MM:SS:FF` (NDF) or `HH:MM:SS;FF` (DF) | frame number → time (see TimeBase) |
| `Frame(u64)` | `1234f` (research R3) | frame number → time |

**Timecode** `{ hours: u8, minutes: u8, seconds: u8, frames: u16, drop: bool }`. The text the
user wrote is kept beside it (`TimeRef::written()`, for the dry run and the manifest writers), and
is **not** part of equality: `1:0:0:0` equals `01:00:00:00`.

Grammar rules (table-tested, constitution III):

- Exactly four numeric fields with the last separator `:` → NDF timecode; last separator `;` →
  DF timecode. Any other `;` is an error. (Clarification 2: `.` before the last field never makes
  timecode.)
- Minutes and seconds must be 0–59; hours 0–23 (SMPTE timecode wraps at 24 h; a later time is an
  error, not a wrap). Frames are checked against the rate only at resolve time.
- Three-field clock times (`00:01:30`) and anything with a decimal point keep today's meaning.

**EndRef** extends today's `EndSpec`: `At(TimeRef) | Duration(TimeRef) | EndOfMedia`. A
duration written as timecode or frames is a **length** in frames: the start-timecode tag is not
subtracted from it.

**Validation at parse time** (no source): field ranges, the separator rules, the 24-hour limit,
the frame-number form. **At resolve time** (with the source): frames < nominal rate, drop-frame
only at 29.97/59.94, no skipped drop-frame labels, not before the start timecode, a video stream
exists.

## TimeBase (`cutlist/timebase.rs`, new)

What a source contributes to resolving times; built once per source from the probe.

| Field | Source | Notes |
|---|---|---|
| `rate: Option<Rational>` | video stream `r_frame_rate` when the stream is CFR (it equals `avg_frame_rate` within 0.1%), otherwise `avg_frame_rate` | `None` for audio-only sources → timecode and frames refused (spec Story 2, scenario 7) |
| `nominal_fps: Option<u32>` | `rate` rounded: 24000/1001 → 24, 30000/1001 → 30, 60000/1001 → 60 | the timecode frame count per second |
| `drop_frame_allowed: bool` | `rate` within 0.1% of 30000/1001 or 60000/1001 (research R1) | |
| `start_timecode: Option<Timecode>` | `timecode` tag, stream first, then format, then a `tmcd` data stream (research R2); `--start-timecode` overrides | invalid → error when a timecode is used (spec edge case) |
| `zero: Ts` | `MediaInfo::zero_point()` | today's "time 0 is the first video frame" |
| `vfr: bool` | `StreamInfo::is_vfr()` | frame numbers then need the frame index |
| `duration: Option<Ts>` | as today | for clamping and "end of video" |

Chapter times from the probe are shifted to user time (`chapter − zero`, clamped at 0).

**Resolving** (`TimeBase::resolve(&TimeRef) -> Result<ResolvedTime, ResolveError>`):

- `Timecode` → frame number `n` (drop-frame formula for DF; `n − start_timecode_frames`, refused
  if negative) → time `n × den / num`.
- `Frame(n)`: constant rate → `n × den / num`; VFR → the `n`-th presentation time in the frame
  index (from smart cut's packet index, read up to frame `n` only, cancellable).
- The result keeps the frame number and the original text: `ResolvedTime { at: Ts, frame:
  Option<u64>, written: Option<String> }`. `at` is the frame's exact start rounded down to the
  microsecond; the cut boundary tolerance is in research R5.

## CutSource (`request.rs`, extended)

`SourceRequest` also gains `start_timecode: Option<StartTimecode>` (`Tc(Timecode)` or `None`),
set by `--start-timecode` or a manifest's `start_timecode`.

Where a `SourceRequest`'s clips come from. Today's `clips: Vec<ClipRequest>` becomes the `Clips`
variant; the other variants are expanded after the probe.

| Variant | Fields | From |
|---|---|---|
| `Clips(Vec<ClipRequest>)` | as today; `start`/`end` are now `TimeRef`/`EndRef` | `-s/-e/-d`, clip lists, manifests |
| `Chapters { select: ChapterSelect }` | `ChapterSelect { numbers: Vec<RangeInclusive<u32>>, titles: Vec<String> }`; both empty = all; otherwise the union. A selection matching nothing is an error | `--chapters`, `--chapters-title`, manifest `chapters` |
| `List(CutList)` | a parsed, checked cut list | `--list FILE [--list-kind KIND]`, manifest `cut_list` |

## CutList and CutEntry (`cutlist/mod.rs`, new)

`CutList { kind: CutListKind, file: PathBuf, entries: Vec<CutEntry>, skipped: Vec<SkippedEntry>,
fcm: Option<Fcm> }`

`CutListKind`: `Clips` (today's clip list), `YouTube`, `Edl`, `LosslessCut` (FR-011). Chapters
aren't a file kind; they are `CutSource::Chapters`.

`CutEntry { start: TimeRef, end: EntryEnd, name: Option<String>, origin: Origin, note:
Option<EntryNote> }`

- `EntryEnd`: `At(TimeRef)` | `Duration(TimeRef)` | `NextStart` (YouTube: filled from the next
  entry while parsing; the last becomes `EndOfMedia`) | `EndOfMedia`.
- `EntryNote`: `Transition { kind: D | W, frames: u32 }` (Clarification 3: shown in the dry run).

`SkippedEntry { origin: Origin, code: SkipCode, message: String }`

**Parsing is complete before anything runs (FR-012)**: every parser returns `Result<CutList,
Vec<Issue>>`, collecting every problem with its file and line (or event number). Errors use the
existing `IssueCode::InvalidInput` and exit code 3.

## Origin (`request.rs`, extended)

Where one clip came from (FR-017), carried to the dry run, the results and the desktop queue.

| Variant | Fields | Display |
|---|---|---|
| `Cli`, `Gui`, `Line`, `JsonPath` | as today | as today |
| `Chapter` | `number: u32` (1-based), `title: Option<String>` | `chapter 3 "Setup"` |
| `EdlEvent` | `file`, `line: usize`, `event: u32`, `reel: String`, `clip_name: Option<String>` | `cuts.edl:14 event 003` |
| `ListLine` | `file`, `line: usize`, `list_kind: CutListKind` (not `kind`: that is the tag) | `chapters.txt:4` |

`Origin` serialises with a `kind` tag today; the new variants only add values (FR-018). Manifest
clips may carry it as an informational `from` object, which the desktop writes so that its
expanded imports read back unchanged (FR-015).

## SkipCode (`error.rs`, extended)

Stable, `SCREAMING_SNAKE_CASE` in JSON, each with a message (research R4, R6).

| Code | When |
|---|---|
| `EMPTY_CHAPTER` | a chapter or entry with no length after resolving |
| `EDL_AUDIO_ONLY` | an EDL event on audio tracks only |
| `EDL_OTHER_SOURCE` | an event whose clip or reel isn't the named video's (Clarification 1) |
| `EDL_TRANSITION_OUTGOING` | the zero-length outgoing line of a dissolve or wipe (Clarification 3) |
| `EDL_ZERO_LENGTH` | any other event whose source in equals its source out |
| `EDL_KEY` | a key event (`K`, `KB`, `KO`) |
| `EDL_SPEED_CHANGE` | an event with an `M2` retime |
| `EDL_GENERATOR` | black or bars reels (`BL`, `BLACK`, `BARS`) |
| `NOT_SELECTED` | a chapter left out by `--chapters-select`/`--chapters-title` (listed only with `--verbose`/JSON) |

`NO_CHAPTERS` isn't a skip code. It's an issue: a warning per source, promoted to an error (exit
5) only when nothing was planned (research R6).

## ResolvedClip

Today's `ClipRequest` after resolution, plus its provenance. The planner sees `start: Ts`, `end:
EndSpec` exactly as now; the dry run also gets:

| Field | Type | Notes |
|---|---|---|
| `origin` | `Origin` | FR-017 |
| `written` | `{start, end}` of `Option<String>` | the original timecode or frame text, when not a clock time |
| `frames` | `{start, end}` of `Option<u64>` | frame numbers, when known |
| `note` | `Option<EntryNote>` | transitions |

## Naming

Names from chapter titles, EDL clip names and labels go into today's `{name}` (and so
`{name-or-range}` in every default template). The existing sanitiser and collision rules apply
(FR-014); when a name is empty after sanitising, `{name-or-range}` already falls back to the
range, and the default templates' `{index:03}` keeps names unique within a source. No new
placeholder is needed; `{chapter}`/`{event}` aren't added (Complexity: not needed).

## State and Lifecycle

```text
text ──parse──► TimeRef/CutList ──probe──► TimeBase ──resolve──► ResolvedClip ──► Job (as today)
           │ errors: all reported, exit 3     │ errors per entry, exit 3      skipped: listed, not an error
```

`MediaInfo.chapters` and `timecode_tag` are `#[serde(skip_serializing_if = …)]`, so `info`
JSON and `bindings/MediaInfo.ts` only change when they hold something.

No new persistent state. The desktop's manifest keeps the written text (`"start":
"01:00:10:12"`, `"chapters": "all"`) so it reads back unchanged (FR-015).
