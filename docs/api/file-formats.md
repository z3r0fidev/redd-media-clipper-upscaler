# rmedia File Formats

This page is the reference for every text format rmedia reads or writes: the time grammar, clip
lists, path lists, JSON and CSV manifests, and output name templates. It also covers how
options are layered.

Authoritative sources: `crates/rmedia-core/src/{time.rs,input/*.rs,plan/naming.rs,request.rs}`.
Contracts: `specs/001-video-clipping/contracts/{cliplist-format.md,manifest.schema.json,manifest-csv.md}`.
Where code and contract differ, this page follows the code and says so.

Clip lists, path lists and JSON or CSV manifests are read up to **16 MiB** (security L4); a
bigger file is refused with `the file is larger than 16 MiB (<path>)` (paths on stdin: `the
paths on stdin are larger than 16 MiB`) and nothing runs. Real files are far smaller: 16 MiB
holds about 400,000 clip list lines.

## Time Grammar

Implemented by `Ts::parse` and `EndSpec::parse` (`time.rs`). Leading and trailing whitespace is
ignored.

| Form | Examples | Rules |
|---|---|---|
| Seconds | `0`, `90`, `90.5`, `0.000001` | At most 12 integer digits and 6 fractional digits. `.` decimal separator only. |
| Clock `[HH:]MM:SS[.frac]` | `1:30`, `01:30.5`, `00:01:30.500`, `00:01:30,500`, `90:00`, `100:00:00` | 2 or 3 fields. The seconds field has 1–2 integer digits and an optional `.` or `,` fraction. Non-leading fields must be below 60 and at most 2 digits. The leading field may exceed 59. |
| Units | `1h`, `2m`, `90s`, `1m30s`, `1h2m3.5s`, `1.5m`, `500ms`, `1s500ms` | Units `h`, `m`, `s`, `ms` in descending order, each at most once. Values may have decimals. No spaces between number and unit. |
| End of media | `end` (case-insensitive) | Ends only |
| Duration | `+15`, `+1:00`, `+30s`, `+150f`, `+00:00:06:00` | Ends only: `+` followed by any position form |
| Timecode (0.6.0) | `01:00:10:12` | `HH:MM:SS:FF`, non-drop-frame: exactly 4 fields, hours at most 23, minutes and seconds at most 59, frames below the frame rate |
| Drop-frame timecode (0.6.0) | `00:09:59;28` | A `;` before the frames, and only there. Only at 29.97 and 59.94 fps. Labels that drop-frame skips (`00:01:00;00`, `;01` at 29.97) are refused |
| Frame number (0.6.0) | `1234f`, `+150f` | A whole, 0-based frame number followed by `f`; with `+`, a length in frames |

Timecode and frame numbers need the video, so they are resolved while planning, not parsed
alone:

- **Timecode** becomes a frame number, minus the video's start timecode (its `timecode` tag;
  `--start-timecode` or the manifest's `start_timecode` overrides it, and `none` counts from
  `00:00:00:00`). The frame's time is rounded down to the microsecond.
- **Frame numbers** count at the video's frame rate. On a variable-frame-rate video, `1234f` is
  the 1235th frame shown.
- **The frame rate** is ffprobe's `r_frame_rate`, or its `avg_frame_rate` when the two disagree,
  each snapped to the nearest NTSC rate (23.976, 29.97, 47.952, 59.94, 119.88) within 0.05%.
- **Drop-frame and non-drop-frame don't mix.** A position must be in the same kind as the video's
  start timecode (`;` for a drop-frame start, `:` otherwise); a mix is refused, and so is an EDL
  whose `FCM` differs from the start timecode. Give another start with `--start-timecode`.
- **A length** in timecode (`+00:00:06:00`) or frames (`+150f`) is a length: the start timecode
  is not subtracted. A length takes `:` only, because drop-frame labels are positions.
- **Audio-only sources** have no frames: timecode and frame numbers are refused for them.

Real errors (exit 3):

```text
error: command line: 00:00:10:25: frame 25 doesn't exist at 25 frames per second (00 to 24)
error: command line: drop-frame timecode (with ';') exists only at 29.97 and 59.94 fps; this video counts 25 frames per second, so write ':' before the frames
```

A `.` or `,` before the last field is always a fraction, so `00:01:30.50` is still 90.5 s.
Shells read `;` as a command separator: quote drop-frame timecode (`-s '00:09:59;28'`).

**Rejected** (from the unit tests): empty input, negative values (`-1`, `-0:30`), `1:7x`, `1:60`,
`01:60:00`, five fields, `;` anywhere but before the frames (`00;00:10:12`), `12.5f`, `f12`, `:30`, `1:`, `1.2.3`, exponents (`1e3`), `90,5` (a comma decimal is only
valid in clock form), more than 6 fractional digits, hex, units out of order (`1m1h`) or repeated
(`1s1s`), `5 s`, `inf`, `NaN`, and non-ASCII digits.

Error text: `invalid time "<input>": <reason>`, for example
`invalid time "1:7x": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s`.

In JSON, times may also be numbers of seconds (≥ 0, finite). Timecode and frame numbers must be
strings.

## Clip Lists

A clip list holds one clip per line for one video. The same list is applied to every input of
`rmedia clip -l FILE` and of the desktop app's **Import list…** (`input/cliplist.rs`). Since
0.6.0 its times may be timecode or frame numbers, and `-l` also reads the
[cut-list formats](#cut-lists).

```text
START  END        [NAME...]
START  +DURATION  [NAME...]
```

- UTF-8; a BOM on the first line is tolerated; LF or CRLF line endings.
- Fields are separated by whitespace or a comma plus optional whitespace.
- **Decimal comma rule:** a comma directly between `:SS` and exactly three digits that end the
  field (`00:01:30,500`) is a decimal separator. Every other comma separates fields.
- `END` may be `end`. `NAME` is the rest of the line, trimmed; one leading comma separator is
  dropped. Names may contain spaces and commas (`1m +30s a, b` → name `a, b`).
- **Comments:** a line whose first non-blank character is `#`, or a ` # ` (a `#` with whitespace
  or the line end on both sides) up to the end of the line. A `#` inside a name such as `goal #3`
  is kept. Blank lines are ignored.
- A list with no clips is an error.

```text
# highlights for match 12
0:45          1:10   opening goal
00:03:15.250  +20    save
12:00,500     end
```

**Errors** are all reported before anything runs (exit 3), as `<file>:<line>: <reason>`. Real
example:

```text
error: /work/bad.txt:3: missing end after "0:05" (use END, +DURATION or end)
error: /work/bad.txt:4: invalid time "1:7x": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s
```

File-level problems (unreadable file, empty list) have no line number. Times beyond the video,
and end not after start, are reported at plan time with the same origin, for example
`<file>:<line>: end (…) is not after start (…)`.

## Cut Lists

Added in 0.6.0 (feature 006). `rmedia clip --list FILE` and the desktop's **Import cut list…**
read four formats; `--list-kind` names one, and `auto` (the default) tells them apart:

| `--list-kind` | Format | Chosen by `auto` when |
|---|---|---|
| `clips` | [Clip list](#clip-lists) | Nothing else matches |
| `youtube` | YouTube chapter text | Never: name it |
| `edl` | CMX3600 EDL | The file ends in `.edl`, or starts with `TITLE:`, `FCM:` or an event line |
| `losslesscut` | LosslessCut CSV, times | The first row is LosslessCut's `Start`, `Start,End` or `Start,End,Name` header |
| `losslesscut-frames` | LosslessCut CSV, frame numbers | Never: name it |

Every format: UTF-8 (a BOM is accepted; other encodings are refused), LF or CRLF, at most 16 MiB.
The whole file is checked before anything runs, and every problem is reported at once as
`<file>:<line>: <reason>` (exit 3).

### YouTube Chapter Text

The chapter list from a YouTube description:

```text
0:00 Intro
1:30 - Setup
[12:05] Result
1:02:03 | Q&A
```

- Each line is a time (`[H:]M:SS`, with an optional fraction), optionally in `( )` or `[ ]`, then
  a separator (spaces, with any of `-`, `–`, `—`, `:`, `|`), then the title. Blank lines are
  skipped.
- Each chapter ends where the next starts; the last ends at the end of the video. The title is
  the clip's name.
- Errors: a line that doesn't start with a time (`Intro 0:00`), times that don't increase, a
  start at or after the end of the video.
- Warnings (the clips are still cut): the first chapter doesn't start at `0:00`; fewer than 3
  chapters; a chapter under 10 s. YouTube itself needs all three.

### CMX3600 EDL

An edit decision list exported from an editor (DaVinci Resolve, Premiere and others):

```text
TITLE:   test
FCM: NON-DROP FRAME
001  AX V     C        00:00:04:05 00:00:04:14 01:00:00:00 01:00:00:09
* FROM CLIP NAME:  plain.mp4
002  AX V     C        00:00:04:14 00:00:04:14 01:00:00:09 01:00:00:09
002  AX V     D    010 00:00:08:08 00:00:08:18 01:00:00:09 01:00:00:19
* FROM CLIP NAME:  plain.mp4
* TO CLIP NAME:  plain.mp4
003  AX AA    C        00:00:10:00 00:00:12:00 01:00:00:19 01:00:02:19
```

- An event line is `NNN REEL CHANNEL TRANSITION [DUR] SRC_IN SRC_OUT REC_IN REC_OUT`. `FCM:`
  sets drop-frame or non-drop-frame for the events after it; inside an EDL the separator before
  the frames (`:`, `;` or `.`) is ignored and `FCM` decides.
- Each kept video event is one clip, from its source in (included) to its source out (excluded),
  read as timecode against the video: the video's start timecode is subtracted. Record times are
  ignored; no timeline is rebuilt.
- A dissolve (`D`) or wipe (`W`) is two lines with one event number. The incoming line is cut over
  its whole source range and marked `dissolve N` or `wipe N`, without the effect.
- The name is `* FROM CLIP NAME:` (for a transition's incoming line, `* TO CLIP NAME:`), else
  `event NNN`.
- Which events belong to the video: see `--edl-source` in the
  [CLI reference](cli-reference.md#cut-by-chapters-or-a-cut-list).
- Events that give no clip are skipped with a code (`EDL_AUDIO_ONLY`, `EDL_TRANSITION_OUTGOING`,
  `EDL_ZERO_LENGTH`, `EDL_KEY`, `EDL_SPEED_CHANGE`, `EDL_GENERATOR`, `EDL_OTHER_SOURCE`; see
  [JSON Output › Cut Lists](json-output.md#cut-lists)).
- Errors: a malformed event line or timecode; `FCM: DROP FRAME` for a video without drop-frame;
  no event for the video (the message lists the sources found and suggests `--edl-source`); an
  `FCM` that differs from the kind of the video's start timecode;
  every event outside the video (the message suggests `--start-timecode`).

Editors give files without timecode the start `01:00:00:00`. If the video has no timecode tag,
run with `--start-timecode 01:00:00:00` (or set `start_timecode` in a manifest).

### LosslessCut CSV

A CSV of segments exported from LosslessCut:

```text
Start,End,Name
00:01:54.612,00:03:09.053,"Goal, replay"
200.5,,Last
```

- RFC 4180 (`,` separators, `"…"` quoting, `""` for a quote). The header row is skipped when the
  first row is `Start`, `Start,End` or `Start,End,Name` (plus tag columns).
- Columns: start, end (empty or `undefined` is the end of the video), name, then tags, which are
  ignored and noted once in the dry run.
- `losslesscut` reads times in rmedia's [time grammar](#time-grammar), which covers both of
  LosslessCut's time exports (seconds and `HH:MM:SS.mmm`). `losslesscut-frames` reads whole,
  0-based frame numbers.
- Errors: a time that doesn't parse, an end not after its start, a header with no rows.
- Rows keep their file order.

## Path Lists (`--inputs-from`)

`input/pathlist.rs`:

- One path per line. Lines are used verbatim apart from a trailing `\r`, so leading and trailing
  spaces in names are kept.
- A line whose first non-blank character is `#` is a comment. To name a file starting with `#`,
  write `./#name`.
- Blank lines are ignored. A BOM on the first line is tolerated.
- Relative paths resolve against the list file's folder, or the working directory for stdin
  (`-`).

`rmedia scan --paths` produces this format and never prints names containing line breaks or
invalid UTF-8.

## JSON Manifest (v1)

Schema: `specs/001-video-clipping/contracts/manifest.schema.json`. Parser:
`input/manifest_json.rs`. The desktop queue uses the same document (`apps/desktop/src/lib/manifest.ts`).

```json
{
  "version": 1,
  "defaults": { "mode": "fast", "output_dir": "clips" },
  "videos": [
    { "input": "match12.mkv",
      "clips": [ { "start": "0:45", "end": "1:10", "name": "opening goal" } ] },
    { "input": "match13.mp4", "options": { "mode": "accurate" },
      "clips": [ { "start": 30, "duration": 12.5 },
                 { "start": "12:00", "end": "end", "options": { "container": "mkv" } } ] }
  ]
}
```

### Structure

| Path | Type | Required | Notes |
|---|---|---|---|
| `version` | integer | Yes | Must be `1` |
| `defaults` | options object | No | Manifest-wide defaults (see [Option layering](#option-layering)) |
| `videos` | array, ≥ 1 | Yes | |
| `videos[].input` | string | Yes | Relative paths resolve against the manifest's folder |
| `videos[].options` | options object | No | Per-video overrides |
| `videos[].clips` | array, ≥ 1 | Yes, unless upscaling is on for the video | Left out with upscaling on: the whole video is one job (see [Upscaling](#upscaling-in-manifests)) |
| `clips[].start` | time | Yes | Number of seconds or a grammar string. **No** `+`. |
| `clips[].end` | time | No | Number = position. String = `end`, `+DURATION` (a duration), or a position. |
| `clips[].duration` | time | No | Number or string; a leading `+` is optional. Not allowed together with `end`. |
| `clips[].name` | string | No | A blank name counts as no name |
| `clips[].options` | options object | No | Per-clip overrides |

A clip with neither `end` nor `duration` runs to the end of the video.

### Options Object

| Key | Values | Notes |
|---|---|---|
| `mode` | `"fast"` \| `"accurate"` \| `"smart"` | `smart` added in 0.4.0 ([Smart cut in manifests](#smart-cut-in-manifests)) |
| `smart_fallback` | boolean | 0.4.0. Default `true`: a smart job that cannot be smart-cut runs in accurate mode. `false` makes that an error (strict mode) |
| `output_dir` | string | Relative folders resolve against the manifest's folder |
| `name_template` | string | See [Name templates](#name-templates) |
| `container` | string | Output extension; a leading `.` is ignored |
| `on_exists` | `"skip"` \| `"overwrite"` \| `"rename"` | |
| `audio` | `"all"` \| `"none"` \| array of 1-based track numbers | |
| `subtitles` | `"all"` \| `"none"` | |
| `upscale` | upscale object | Feature 002; see [Upscaling in manifests](#upscaling-in-manifests) |
| `gif` | GIF object | Feature 003; see [GIFs in manifests](#gifs-in-manifests) |
| `fit` | fit object | Feature 005; see [Fit in manifests](#fit-in-manifests) |

### Upscaling in Manifests

Contract: `specs/002-mobile-upscale/contracts/manifest-upscale.md`. The manifest stays at
version 1; 001 manifests run unchanged.

```json
{ "version": 1, "defaults": { "upscale": {} },
  "videos": [ { "input": "low.mp4" },
              { "input": "land.mp4", "options": { "upscale": { "preset": "reddit-916" } },
                "clips": [ { "start": 1, "end": 5, "name": "pan" } ] },
              { "input": "slides.mp4", "options": { "upscale": { "reframe": "blur", "tier": "cpu" } } } ] }
```

This writes `upscaled/low_phone-fill.mp4` (1080x2340), `clips/land_001_pan_reddit-916.mp4`
(1080x1920) and `upscaled/slides_phone-fill.mp4` (1080x2340).

| Key | Values | Notes |
|---|---|---|
| `enabled` | `true` \| `false` | `false` turns upscaling off at this level |
| `preset` | preset id | See `rmedia upscale --list-presets` |
| `reframe` | `"smart"` \| `"center"` \| `"blur"` | |
| `tier` | `"auto"` \| `"cpu"` \| `"gpu"` \| `"ai"` | |
| `hdr` | `"sdr"` \| `"keep"` | |
| `motion` | `"calm"` \| `"normal"` \| `"fast"` | |
| `crf` | 0–51 or `null` | `null` resets a crf set at a higher level to the preset's |

- An `upscale` object turns upscaling on at its level (`{}` with the defaults), unless it says
  `"enabled": false`. Fields layer defaults < video < clip, one by one; unknown fields are
  rejected.
- A video without `clips` is valid only when upscaling is on for it; otherwise the error is at
  `videos[i]`: `no clips for this video (list clips, or turn upscaling, GIF export or a fit on to process the whole video)`.
- `mode` does not apply to upscaled jobs. A `container` other than `mp4` that the manifest sets
  for an upscaled job is an error at the object that set it, for example
  `videos[3].options.container: upscaled outputs are always .mp4; container "mov" cannot be used`.
- `rmedia batch` upscale flags fill the fields of upscaled videos under these values; `--upscale`
  turns upscaling on for every video ([CLI reference](cli-reference.md#rmedia-batch)).

### GIFs in Manifests

Added in 0.3.0 (contract `specs/003-gif-export/contracts/manifest-gif.md`). `gif` may appear in
`defaults`, a video's `options` and a clip's `options`; layers apply defaults → video → clip,
field by field, and `"enabled": false` turns GIF export off for that layer and below. Unknown keys
are errors with the line number.

```json
{"version":1,"defaults":{"gif":{"target":"reddit-post","shape":"4:5"}},
 "videos":[{"input":"game.mkv","clips":[
   {"start":"1:02","end":"1:09"},
   {"start":"2:10","end":"2:14","options":{"gif":{"target":"reddit-comment","allow_trim":true}}},
   {"start":"3:00","end":"3:20","options":{"gif":{"format":"mp4"}}}]},
  {"input":"clip.mp4","options":{"gif":{"budget":{"soft":5000000},"loop":3}}}]}
```

Keys: `enabled`, `target`, `format` (`gif`/`mp4`), `engine` (`auto`/`builtin`/`gifski`),
`strict_engine`, `optimise`, `allow_trim`, `loop` (`"forever"` or 1–65535 plays), `shape`
(`source`/`9:16`/`4:5`/`1:1`), `framing` (`smart`/`center`/`blur`), `width`, `fps`, `colours`,
`lossy` (numbers, `null` = the target's), `dither` (`"none"`, `"floyd_steinberg"`,
`"sierra2_4a"`, `{"bayer":0..5}`), and `budget` (`{"soft":bytes,"hard":bytes}`; `null` = no
search; `soft` alone sets `hard` too). A video without `clips` and GIF on is one whole-video
job. `container` is ignored for GIF jobs (`format` decides). `gif` with `upscale` is one GIF job;
the upscale is skipped with a note.

### Smart Cut in Manifests

Added in 0.4.0 (feature 004). `mode: "smart"` and `smart_fallback` work at all three levels
(`defaults`, a video's `options`, a clip's `options`), layered like every other option: the clip
beats the video, which beats the defaults.

```json
{"version":1,
 "defaults":{"mode":"smart","output_dir":"clips"},
 "videos":[
   {"input":"match.mp4","clips":[
     {"start":"3.32","end":"20.72"},
     {"start":"61","end":"+30","options":{"smart_fallback":false}}]},
   {"input":"phone.mp4","options":{"mode":"accurate"},"clips":[{"start":0,"end":5}]}]}
```

- A job that also upscales or makes a GIF is re-encoded anyway: it runs as accurate with a
  `SMART_NOT_APPLIED` notice.
- Manifests written for 0.3.0 read exactly as before; nothing about them changes.

### Fit in Manifests

Added in 0.5.0 (feature 005; contract `specs/005-budgeted-reddit-video/contracts/manifest-fit.md`).
`fit` may appear in `defaults`, a video's `options` and a clip's `options`; layers apply defaults
→ video → clip, field by field, and `"enabled": false` turns the fit off for that layer and below.

```json
{"version":1,"defaults":{"fit":{"target":"reddit-video"}},
 "videos":[{"input":"talk.mp4","clips":[
   {"start":"00:10","end":"03:10"},
   {"start":"05:00","end":"25:00","options":{"fit":{"allow_trim":true}}},
   {"start":"30:00","end":"31:00","options":{"fit":{"target":"sub-50mb","max_size":"40MB"}}},
   {"start":"40:00","end":"41:00","options":{"fit":{"enabled":false}}}]},
  {"input":"short.mp4"}]}
```

| Key | Values | Notes |
|---|---|---|
| `enabled` | boolean | Any other `fit` key turns the fit on; `false` turns an inherited fit off |
| `target` | string | A video target id (default `reddit-video`) |
| `max_size` | `"50MB"`, `"8MiB"` or bytes | Lowers the target's cap; `null` clears an override from a lower layer |
| `max_length` | a duration (`"5:00"`) or seconds | Lowers the target's length limit; `null` clears an override |
| `allow_trim` | boolean | Keep the start of a range that is too long instead of refusing it |

- A video without `clips` is one whole-video job when a fit is on.
- `fit` with `gif` on the same clip is refused, as is `fit` with an `upscale` that keeps HDR
  (`"hdr": "keep"`). Unknown keys are errors, as elsewhere.
- `fit` with `upscale` fits the upscaled output: the preset sets the shape, the target the caps.
- `batch --fit TARGET` (and the other `--fit-*` flags) fits every clip whose manifest does not set
  a fit; the manifest's own `fit` values win.

### Cut Lists in Manifests

Added in 0.6.0 (feature 006). A video may take its clips from one of `clips`, `chapters` or
`cut_list` (not two), and may set `start_timecode`:

```json
{"version":1,"videos":[
  {"input":"talk.mkv","chapters":"all"},
  {"input":"talk2.mkv","chapters":{"numbers":"2,4-6","titles":["Q&A"]}},
  {"input":"a.mov","cut_list":{"path":"cuts.edl","kind":"edl","edl_source":"clip_A"},
   "options":{"mode":"smart"}},
  {"input":"b.mp4","start_timecode":"01:00:00:00",
   "clips":[{"start":"01:00:10:12","end":"01:00:20:00","name":"tc"},
            {"start":"250f","duration":"+150f"}]}]}
```

| Key | Level | Values | Notes |
|---|---|---|---|
| `chapters` | video | `"all"`, or `{"numbers": "2,4-6", "titles": [...]}` | As `--chapters-select` and `--chapters-title` |
| `cut_list` | video | `{"path", "kind"?, "edl_source"?}` | `path` is relative to the manifest; `kind` as `--list-kind` (default `auto`) |
| `start_timecode` | video | timecode or `"none"` | As `--start-timecode` |
| `from` | clip | an `origin` object | Written by the desktop for imported clips; rmedia keeps it and does not cut by it |

Errors are located by JSON path (`videos[2].cut_list.kind`); errors inside the list file use its
own `<file>:<line>`. A video with `chapters` but none in the file gets `NO_CHAPTERS`, as on the
command line.

### Strictness and Errors

- Unknown fields are rejected at every level (`deny_unknown_fields`), for example
  ``unknown field `bogus`, expected one of `version`, `defaults`, `videos` ``.
- Syntax and type errors stop parsing. They are reported with the line number, and the message
  ends in `at line L column C`.
- Semantic errors (bad times, `end` and `duration` together, empty `clips`, wrong `version`) are
  all reported at once, located by JSON path. Real example:

  ```text
  error: /work/bad2.json:videos[0].clips[0].start: invalid time "1:7x": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s
  error: /work/bad2.json:videos[0].clips[1]: give either end or duration, not both
  ```

### Written by the Desktop App

The desktop **Export…** to `.json` writes the queue manifest with the app's **Settings** defaults
folded into `defaults`; values already in the queue's `defaults` win (`ops::with_settings_defaults`).
`rmedia batch` on the export therefore reproduces the app's run.

`manifest_json::write` (used for the queue built from clip lists and opened manifests) writes
`version`, `defaults` and `videos`. Each time is written as it was entered (since 0.6.0, so
timecode and frame numbers stay timecode and frame numbers); times without written text that are
exact to the millisecond are written as `HH:MM:SS.mmm` strings, and other times as seconds. Empty per-video `options` are
omitted. A parse → write → parse round trip is lossless (unit-tested).

## CSV Manifest

Contract: `contracts/manifest-csv.md`. Parser and writer: `input/manifest_csv.rs`.

```csv
input,start,end,duration,name,mode,output
match12.mkv,0:45,1:10,,opening goal,,
match13.mp4,30,,12.5,,accurate,
match13.mp4,12:00,end,,,accurate,
```

- RFC 4180 CSV, UTF-8, BOM tolerated. Quoted fields may contain commas, `""` and newlines.
- A header row is **required**. Column names are case-insensitive and may come in any order.
  Unknown and duplicate columns are errors. `input` and `start` are required columns.
- Lines starting with `#` are comments, including above the header. Fields are trimmed.
- **Formula guard** (0.5.0). rmedia writes a cell that starts with `=`, `+`, `-` or `@` with a
  leading `'` (`'-take 2`), so a spreadsheet shows it as text instead of running it. When reading,
  one leading `'` is dropped if the next character is `=`, `+`, `-`, `@` or `'`, so exported
  files read back unchanged. A hand-written cell that starts with `'` and anything else is read
  as it is.

| Column | Required | Meaning |
|---|---|---|
| `input` | Yes | Video path (relative → manifest's folder). `a.mp4` and `./a.mp4` are the same source. |
| `start` | Yes | Time; never `+` |
| `end` | No | Time, `end`, or `+DURATION` |
| `duration` | No | Time; a leading `+` is optional; not together with `end` |
| `name` | No | Clip name |
| `mode` | No | `fast` \| `accurate` \| `smart` (case-insensitive; `smart` added in 0.4.0) |
| `smart_fallback` | No | `true` \| `false` (case-insensitive), or empty for the default (`true`). 0.4.0 |
| `output` | No | Output folder for this clip (relative → manifest's folder) |
| `upscale_preset` | No | Preset id, or `off` to turn upscaling off for the row (feature 002) |
| `upscale_reframe`, `upscale_tier`, `upscale_hdr`, `upscale_motion` | No | Same words as the JSON `upscale` object (case-insensitive) |
| `upscale_crf` | No | 0–51 |
| `gif_target` | No | Target id, or `off` to turn GIF export off for the row (not with other `gif_*` cells) |
| `gif_format`, `gif_shape`, `gif_framing`, `gif_engine` | No | Same words as the JSON `gif` object |
| `gif_width`, `gif_fps`, `gif_colours`, `gif_lossy` | No | Whole numbers (64–1920, 1–50 for a GIF / 60 for MP4, 2–256, 0–200) |
| `gif_dither` | No | `none`, `bayer`, `bayer:S`, `floyd-steinberg`, `sierra` |
| `gif_loop` | No | `forever` or plays |
| `gif_budget`, `gif_hard_limit` | No | Sizes (`3MB`, `800k`); `gif_budget=none` turns the search off (not with `gif_hard_limit`) |
| `gif_allow_trim`, `gif_optimise`, `gif_strict_engine` | No | `true`/`false`/`yes`/`no`/`1`/`0` |
| `fit` | No | Video target id, or `none` to turn the fit off for the row (not with other `fit_*` cells). 0.5.0 |
| `fit_max_size` | No | A size (`50MB`, `8MiB`, bytes) |
| `fit_max_length` | No | A duration (`5:00`, `300`) |
| `fit_allow_trim` | No | `true`/`false`/`yes`/`no`/`1`/`0` |
| `chapters` | No | `all`, a selection (`2,4-6`), or `{"numbers": …, "titles": […]}` to select by title. 0.6.0 |
| `cut_list` | No | A cut-list path (relative → manifest's folder). 0.6.0 |
| `cut_list_kind`, `edl_source` | No | As `--list-kind` and `--edl-source`. 0.6.0 |
| `start_timecode` | No | Timecode or `none`, per video. 0.6.0 |
| `from` | No | A clip's origin as JSON, written by desktop exports. 0.6.0 |

- Without `end` and `duration`, a clip runs to the end of the video.
- Any non-empty `upscale_*` cell turns upscaling on for the row. A row with upscaling on and empty
  `start`, `end` and `duration` is the whole video; the `start` column may then be left out of the
  header. `upscale_preset=off` cannot be combined with other `upscale_*` values.
- Rows that share an `input` are grouped into one source, in order of first appearance.
- A row with `chapters` or `cut_list` (0.6.0) stands for that video's clips and must leave
  `start`, `end`, `duration` and `name` empty. `start_timecode` belongs to the video: a blank
  cell takes the value another row of the video gives, and two different values are an error.
- CSV cannot express container, name template, on-exists or stream selection. CLI flags supply
  those (`--container`, `--name`, `--on-exists`); stream selection is unavailable for CSV.
- Errors are reported as `<file>:<line>: <reason>`, all rows at once. Messages include
  `unknown column "x" (allowed: …)`, `column "x" appears more than once`,
  `missing required column "start"`, `input is empty`, `start: invalid time …`,
  `give either end or duration, not both`, `mode must be fast, accurate or smart, not "slow"`,
`smart_fallback must be true or false, not "maybe"`, and
  `malformed row: …`.

**CSV export** from the desktop app resolves each clip's options (defaults < video < clip) and
writes `mode` and `output` on every row. When some row is strict (`smart_fallback: false`), a
`smart_fallback` column follows `mode`, filled on every row; otherwise it is left out, so 0.3.0
exports keep their header. When some row is upscaled, the six `upscale_*` columns are
added and filled in full (`off` for plain rows), so the file reads the same with any CLI defaults.
Other options are not written.

**Equivalence (FR-007):** a JSON and a CSV manifest with the same content produce the same jobs.
This was verified by running `rmedia batch jobs.json --dry-run --json` and the CSV equivalent;
both planned the same outputs, modes and spans.

Any `gif_*` column (or `batch --gif`) makes `start` optional: a row without times is the whole
video. The writer emits the `gif_*` columns only when some job has GIF export on.

The `fit` columns (0.5.0) work the same way: an empty cell inherits from the `--fit` flags, a row
with a fit and no times is the whole video, and the writer adds the four columns only when some
row has a fit.

## GIF Target Files (`gif-targets/*.json`)

Added in 0.3.0. User targets live in `<config>/gif-targets/*.json` (schema
`specs/003-gif-export/contracts/gif-target.schema.json`); a file with a built-in id replaces it.
Invalid files are listed by `rmedia gif --list-targets` and ignored. Fields: `schema` (1), `id`,
`version`, `name`, `description`, `verified`, `budget` `{soft, hard}`, `width`
`{landscape, portrait}`, `floor_width`, `fps`, `floor_fps`, `colours`, `dither`, `stats_mode`,
`sharpen`, `engine` (`builtin`/`best`), `lossy`, `gifski`, `max_duration`, and `mp4`
`{crf, max_fps, hint}` (`hint`: GIF jobs also estimate the MP4's size).

## Video Target Files (`video-targets/*.json`)

Added in 0.5.0 (feature 005; contract `specs/005-budgeted-reddit-video/contracts/video-target.md`).
A video target sets the size cap, length limit and quality settings for `--fit`. User targets
live in `<config>/video-targets/*.json` ([Configuration › File locations](../administration/configuration.md#file-locations)):
at most 64 files of at most 64 KiB each are read, the first 64 by file name; a file whose name has
control or text-direction characters is not read and is reported. An unusable file is reported by
`rmedia doctor`, `rmedia clip --list-fit-targets` and the desktop app's **Settings › Targets**,
and ignored; the other targets stay usable. When two user files have the same id, the first by
file name wins and the second is reported. A user file with a built-in id replaces the built-in
target.

```json
{"schema":1,"id":"sub-50mb","version":1,"name":"r/example rule","verified":false,
 "max_bytes":50000000,"max_duration":300,"long_side":1920,"floor_short_side":480,
 "max_fps":60,"quality":{"crf":20,"max_bpp":0.12,"min_bpp":0.03},
 "audio":{"kbps":128,"floor_kbps":64}}
```

| Field | Meaning |
|---|---|
| `schema` | `1` |
| `id` | 1–40 characters `a-z`, `0-9` or `-`; the name `--fit` uses |
| `version`, `name`, `description`, `verified` | Bookkeeping; `verified: false` shows "unverified" next to the target |
| `max_bytes` | The hard size cap in bytes (64 KiB to 4 GiB); no output is ever larger |
| `max_duration` | The length limit in seconds (above 0, at most 14400) |
| `long_side` | The largest long side in pixels (even, 256–3840); the output is never enlarged |
| `floor_short_side` | The smallest short side the size may be lowered to (at least 144, below the 16:9 short side of `long_side`) |
| `max_fps` | 1–120. Frame rates above this are lowered to it; lower ones are kept |
| `quality.crf` | 0–51: the x264 CRF when the cap is not the limiting factor (quality mode) |
| `quality.max_bpp`, `quality.min_bpp` | Bits per pixel per frame, `0 < min_bpp < max_bpp ≤ 1`: the ceiling (no bigger than needed) and the least before the size is lowered |
| `audio.kbps`, `audio.floor_kbps` | AAC kbit/s (at most 320), and the least it may be lowered to (32 ≤ floor ≤ kbps) |

The built-in `reddit-video` target uses the values above with `max_bytes` 1073741824 (1 GiB) and
`max_duration` 900 (Reddit's limits as of 2026-11-13, unverified).

## Name Templates

`plan/naming.rs`. The template renders a path relative to the output folder. A `/` (or `\`) in
the template creates sub-folders.

| Placeholder | Value |
|---|---|
| `{source}` | Source file name without extension |
| `{index}` | 1-based clip index within its source |
| `{index:0N}` | Index zero-padded to N digits, N = 1–9 (for example `{index:03}` → `007`) |
| `{name}` | Clip name (empty if none) |
| `{name-or-start}` | Name, or `{start}` when unnamed |
| `{name-or-range}` | Name, or `{start}_{end}` when unnamed |
| `{start}`, `{end}` | Requested start / resolved end as `HH-MM-SS.mmm` |
| `{range}` | `{start}_{end}` |
| `{ext}` | Output extension |
| `{preset}` | Device preset id; upscale jobs only (0.2.0) |
| `{target}` | GIF target id (GIF jobs, 0.3.0) or video target id (fit jobs, 0.5.0) |
| `{format}` | `gif`/`mp4`; GIF jobs only (0.3.0) |

- Default: `{source}_{index:03}_{name-or-range}.{ext}`, for example
  `a_001_00-00-10.500_00-00-15.500.mp4` or `a_001_goal.mp4`.
- Multi-source default (more than one source with `-o`): `{source}/{source}_{index:03}_{name-or-range}.{ext}`.
- Upscale defaults (0.2.0): `{source}_{preset}.{ext}` for a whole video, `{source}_{index:03}_{name-or-range}_{preset}.{ext}` for a clip.
- GIF defaults (0.3.0): `{source}_{target}.{ext}` for a whole video, `{source}_{index:03}_{name-or-range}_{target}.{ext}` for a clip, and `{source}/{source}_{index:03}_{name-or-range}_{target}.{ext}` for clips of several sources into one `-o` folder.
- Using `{preset}`, `{target}` or `{format}` in a job of another kind is an error.
- A fit job keeps the default clip and upscale names; its output is always `.mp4`.
- Errors: an unknown placeholder, an unclosed `{`, `{index:0}`, `{index:010}`, and templates that
  yield absolute paths or empty, `.` or `..` parts.
- Sanitizing:
  - Placeholder values cannot introduce `/` or `\` (replaced with `_`).
  - In each component, `< > : " / \ | ? *` and control characters become `_`.
  - Trailing dots and spaces and leading spaces are removed; an empty result becomes `_`.
  - Windows device names (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM1`–`COM9`,
    `LPT1`–`LPT9`, `COM¹²³`, `LPT¹²³`) get a `_` prefix.
  - Components are cut to 240 bytes, keeping the extension.

## Device Preset Files (`presets/*.json`)

Added in 0.2.0 (unreleased). `rmedia upscale` reads user presets from `*.json` files in the `presets`
folder of the config directory ([Configuration](../administration/configuration.md#file-locations)).
A user preset with the same `id` as a built-in replaces it. As for target files, at most 64 files
of at most 64 KiB each are read (since 0.5.0), the first 64 by name, and a file whose name has
control or text-direction characters is skipped. A file that fails validation is
skipped and reported (`warning: preset file … ignored: …`, and `problems` in
`--list-presets --json`). The format is the JSON Schema in
`specs/002-mobile-upscale/contracts/preset.schema.json` (schema version 1). Required keys:
`schema`, `id`, `version`, `name`, `devices`, `width`, `height`, `max_fps`, `video`, `audio`,
`est_bpp`. Optional keys include `description`, `hdr_capable` and `limits`.

```json
{
  "schema": 1, "id": "reddit-916", "version": 1, "name": "Reddit 9:16",
  "devices": ["Reddit full-screen player"],
  "width": 1080, "height": 1920, "max_fps": 60,
  "video": { "codec": "h264", "crf": 18, "preset": "medium", "profile": "high" },
  "audio": { "codec": "aac", "bitrate_k": 192, "copy_if_aac": true },
  "hdr_capable": false,
  "limits": { "max_bytes": 1073741824, "max_duration": 900 },
  "est_bpp": 0.12
}
```

This is the built-in `reddit-916` preset. `id` is lowercase letters, digits and hyphens (at most 40
characters). `video.codec` is `hevc` or `h264`. Manifests choose a preset in their `upscale` block (see
[Upscaling in Manifests](#upscaling-in-manifests)). The `{preset}` name-template placeholder is
valid only for upscale jobs; the default template for upscale is `{source}_{preset}.{ext}`.

## Capability Record (`capability.json`)

Added in 0.2.0 (unreleased). What this machine can run, written by `rmedia doctor` and by the first
upscale after a change, in the state directory
([Configuration](../administration/configuration.md)) as `capability.json`, under the lock file
`capability.lock`. It is rewritten when its `fingerprint` (rmedia, engine and worker versions,
the Vulkan device listing, driver manifests and `VK_*` variables, model hashes) no longer matches,
or on `doctor --recheck`. Deleting it is safe: the next run checks again. The format is the JSON
Schema in `specs/002-mobile-upscale/contracts/capability-record.schema.json` (schema version 1).

| Key | Meaning |
|---|---|
| `schema` | `1` |
| `fingerprint` | SHA-256 (hex) of everything the result depends on |
| `checked_at` | When the checks ran (RFC 3339) |
| `devices` | The Vulkan devices found: `index`, `name`, `kind` (`integrated`, `discrete`, `virtual`, `cpu`, `software`, `other`), `device_id`, `usable` and, when not usable, `reason` |
| `tiers` | `cpu`, `gpu` and `ai`, each with `available` and, as measured, `reason`, `device`, `fps` (self-test frames per second) and, for `ai`, `sec_per_mpx` |
| `demoted` | Tiers turned off after a failure during a real job: `tier`, `error`, `at` |

## Crop Path (`--crop-path`)

Added in 0.2.0 (unreleased). `rmedia upscale --crop-path FILE` writes the smart-reframe crop of one
video as JSON:

```json
{ "schema": 1, "fps": 3.0, "crop": [886, 1920], "x": [0, 0, 12, 25, 31] }
```

`crop` is the crop window `[width, height]` in source pixels and `x` the window's left edge for
each analysed frame, `fps` frames per second of source time from the start of the clip. The
desktop app draws the same path in its crop-path preview.

## Option Layering

Each clip's options are resolved from the lowest to the highest priority:

```text
built-in defaults  <  CLI flags  <  manifest "defaults"  <  videos[].options  <  clips[].options
```

- Built-in defaults (`Options::default`): mode `fast`, output folder `<source folder>/clips`,
  template `{source}_{index:03}_{name-or-range}.{ext}`, container = source, on-exists `skip`,
  audio `all`, subtitles `all`.
- `rmedia batch` uses only the flags that were actually given as defaults; the manifest's own
  values win (unit test `cli_options_are_defaults_below_the_manifest`).
- For CSV, CLI flags are the defaults and each row may set `mode`, `smart_fallback` and `output`.
- In the desktop app, **Settings** defaults sit where CLI flags do, below the queue's manifest
  `defaults` (`ops::queue_request`). A `.json` export writes the same merged `defaults`, so
  `rmedia batch` resolves identical options.
