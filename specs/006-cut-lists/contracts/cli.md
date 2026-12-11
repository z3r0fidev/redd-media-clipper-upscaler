# Contract: CLI (FR-011, FR-013, FR-016, FR-017)

Additions to `rmedia clip` and `rmedia batch`. Every existing flag keeps its meaning (FR-020).
`upscale` and `gif` take `-s/-e` and get the new time forms (time-grammar.md) but not
`--chapters`/`--list` (they cut one range).

## `rmedia clip`

```text
rmedia clip INPUT... --chapters [--chapters-select 2,4-6] [--chapters-title TITLE ...]
rmedia clip INPUT... --list FILE [--list-kind KIND] [--edl-source NAME]
rmedia clip INPUT... -s TIME [-e TIME | -d TIME]          # TIME may now be timecode or Nf
          [--start-timecode TC|none]
          [every existing option: --mode, --upscale…, --gif…, --fit…, -o, --name, --on-exists, --dry-run, --json]
```

| Flag | Values | Default | Notes |
|---|---|---|---|
| `--chapters` | flag | — | One clip per embedded chapter (FR-006). `{index}` is the chapter number |
| `--chapters-select SEL` | `2,4-6` (1-based, file order) | all | Implies `--chapters` |
| `--chapters-title TITLE` | exact title, case-insensitive; repeatable | — | Implies `--chapters`; a union with `--chapters-select` |
| `--list FILE` | path | — | As today, plus the kinds below |
| `--list-kind KIND` | `auto`, `clips`, `youtube`, `edl`, `losslesscut`, `losslesscut-frames` | `auto` | `auto`: `.edl` or `TITLE:`/`FCM:` → edl; LosslessCut header → losslesscut; else clips (R9). Never guesses `youtube` or `losslesscut-frames` |
| `--edl-source NAME` | a clip, file or reel name in the EDL | — | Needs an EDL; picks which source identity applies (R4) |
| `--start-timecode TC\|none` | timecode or `none` | the file's tag | Overrides the file's start timecode for this run (R2) |

`--chapters` joins `--list` in `-s`'s `required_unless_present_any` and conflicts with `-s/-e/-d`
and `--list`. Usage errors (exit 2): any `--chapters*` with `--list` or `-s/-e/-d`;
`--list-kind` without `--list`; `--edl-source` without an EDL list kind; `--list-kind` given
twice.

With several inputs (or folders, `--scan`), a cut list applies to every input, as clip lists do
today. An EDL applies per input by R4's rule: with several inputs, its events go only to the input
whose name they match, and a run where none matches is refused with an `--edl-source` hint.

Drop-frame timecode contains `;`, which shells treat as a command separator: quote it
(`-s '00:09:59;28'`). The guide says so.

## `rmedia batch`

Manifests carry the same choices per video (manifest.md). `batch --chapters` and `batch --list`
aren't added: `batch` takes a manifest.

## Exit codes

| Code | Change |
|---|---|
| `3` | Also: any cut-list parse error, any timecode or frame number that can't resolve, an EDL with no matching source, a chapter selection matching nothing |
| `5` | **New**: `NO_CHAPTERS`: `--chapters` and no input had chapters; nothing was cut. With several inputs where some have chapters, the others are skipped with a `NO_CHAPTERS` warning and the exit code follows the run. (On Windows, 5 is also `ERROR_ACCESS_DENIED`; scripts can rely on it anyway) |

## Dry run (text)

Each clip line adds its origin, and the written time when it wasn't a clock time:

```text
plan: 3 clips from talk.mkv (chapters)
  1  00:00:00.000 → 00:02:00.000  2:00.000  "Intro"         chapter 1
  2  00:02:00.000 → 00:04:00.000  2:00.000  "Setup"         chapter 2
  3  00:04:00.000 → 00:07:00.000  3:00.000  "Result"        chapter 3
skipped: chapter 4 "Credits": EMPTY_CHAPTER (no length)

plan: 2 clips from a.mov (cuts.edl, FCM NON-DROP FRAME, start timecode 01:00:00:00)
  1  00:00:04.200 → 00:00:04.560  0:00.360  "clip_A"   event 001  01:00:04:05 → 01:00:04:14
  2  00:00:08.320 → 00:00:08.720  0:00.400  "clip_B"   event 002  01:00:08:08 → 01:00:08:18  dissolve 10
skipped: event 002 (line 6): EDL_TRANSITION_OUTGOING
```

The JSON form is in json-output.md.
