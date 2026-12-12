# Contract: Cut-List File Formats (FR-007 to FR-012)

All formats: UTF-8 only (a BOM is accepted), LF or CRLF, at most 16 MiB (`MAX_INPUT_BYTES`, as
clip lists). A file is checked completely before anything runs; every problem is reported with
its file and line (FR-012), exit 3. Decisions: [research.md](../research.md) R4, R7, R8.

## Clip list (`clips`), unchanged

`START END|+DUR [NAME]` per line (`docs/api/file-formats.md`). Times now also take the new forms
(time-grammar.md).

## YouTube chapter text (`youtube`)

```text
0:00 Intro
1:30 - Setup
[12:05] Result
1:02:03 | Q&A
```

- Line: optional `(`/`[`, time `[H:]M:SS[.f]`, optional `)`/`]`, separator (whitespace with any
  of `- – — : |`), title. Blank lines skipped.
- Each chapter ends at the next start; the last at the end of the video.
- Errors: a non-blank line not starting with a time (including `Intro 0:00`); times not strictly
  increasing; a start at or after the end of the video.
- Warnings (still cut): first time not 0:00; fewer than 3 chapters; a chapter under 10 s.
- Origin: `file:line`. Name: the title (empty → `{name-or-range}` fallback).

## CMX3600 EDL (`edl`)

```text
TITLE:   dissolve test
FCM: NON-DROP FRAME
001  TST V     C        01:00:04:05 01:00:04:14 01:00:00:00 01:00:00:09
* FROM CLIP NAME:  clip_A
002  TST V     C        01:00:04:14 01:00:04:14 01:00:00:09 01:00:00:09
002  TST V     D    010 01:00:08:08 01:00:08:18 01:00:00:09 01:00:00:19
* FROM CLIP NAME:  clip_A
* TO CLIP NAME:  clip_B
```

- Event line: `NNN REEL CHANNEL TRANSITION [DUR] SRC_IN SRC_OUT REC_IN REC_OUT` (8 or 9
  whitespace-separated fields). `FCM:` sets DF/NDF for the events after it; inside an EDL the
  frames separator (`:`, `;`, `.`) is ignored and `FCM` decides.
- A clip per kept event: source in (inclusive) to source out (exclusive), resolved as timecode
  against the named video (start timecode subtracted). Record times ignored.
- Transitions `D`/`W###`: the incoming line is cut over its full source range and marked
  `transition` (Clarification 3).
- Name: `* FROM CLIP NAME:` (for a transition's incoming line, `* TO CLIP NAME:`), else
  `event NNN`.
- Source matching and skip codes: research R4 (`EDL_AUDIO_ONLY`, `EDL_TRANSITION_OUTGOING`,
  `EDL_ZERO_LENGTH`, `EDL_KEY`, `EDL_SPEED_CHANGE`, `EDL_GENERATOR`, `EDL_OTHER_SOURCE`).
- Errors: a malformed event line or timecode (line number); `FCM: DROP FRAME` for a source
  without DF; an `FCM` whose flavour differs from the video's start timecode (one error per EDL,
  T064 M1); no event matching the named video (lists the source identities found; suggests
  `--edl-source`); every event outside the video (suggests `--start-timecode`).
- Origin: `file:line event NNN`.

## LosslessCut CSV (`losslesscut`, `losslesscut-frames`)

```text
Start,End,Name
00:01:54.612,00:03:09.053,"Goal, replay"
200.5,,Last
```

- RFC 4180 (`,`, `"…"`, `""` escapes). Header skipped when row 1 is exactly `Start`,
  `Start,End` or `Start,End,Name` (+ tag columns), as LosslessCut does.
- Columns: start, end (empty or `undefined` → end of the video), name, tags (ignored; reported
  once in the dry run).
- `losslesscut`: times in rmedia's grammar (seconds and `HH:MM:SS.mmm` cover both exports).
  `losslesscut-frames`: whole frame numbers (0-based), resolved as `Nf`.
- Errors: a time cell that doesn't parse (line); an end not after its start; a header without
  rows.
- Origin: `file:line`. Rows keep file order (LosslessCut doesn't sort).

## Embedded chapters (no file)

Not a file kind: `--chapters` / manifest `chapters` (cli.md, manifest.md; research R6). Origin:
`chapter N "title"`.
