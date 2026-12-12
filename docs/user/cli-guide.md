# Command-Line Guide

## Overview

The `rmedia` command cuts clips from videos without opening the desktop app. Use it to:

* cut one clip from times you already know;
* cut many clips from a clip-list file;
* cut the same clips from every video in a folder;
* run a batch manifest that lists many videos and their clips;
* find the videos in a folder tree;
* use rmedia from scripts, with plans and results in JSON.

This guide is organised by task. For every option and the exact output formats, see the reference
documents:

* [CLI Reference](../api/cli-reference.md)
* [File Formats Reference](../api/file-formats.md): clip lists, JSON and CSV manifests
* [JSON Output Reference](../api/json-output.md)

## Before You Begin

* `rmedia` is installed and on your `PATH`. See [Getting Started](getting-started.md#where-the-command-line-tool-ends-up).
* `rmedia doctor` reports `status:   ready`.

## The Commands

| Command | Purpose |
|---|---|
| `rmedia clip` | Cut clips from one or more videos or folders: one clip with `-s`/`-e`/`-d`, many with `-l LIST`, or one per chapter with `--chapters`. |
| `rmedia upscale` | Make videos phone-ready: scale and reframe each whole video to a device preset. Added in 0.2.0 (unreleased). |
| `rmedia batch` | Run a batch manifest (`.json` or `.csv`) that lists many videos and their clips. |
| `rmedia scan` | Find the videos in folders (recursively) and list them. |
| `rmedia doctor` | Show the video engine in use and its capabilities. |
| `rmedia gif` | Make GIFs (or silent looping MP4s) that fit a Reddit size target. In development (0.3.0). |

Run `rmedia --help` or `rmedia <command> --help` for the built-in help.

## Write Times

Every time value (`-s`, `-e`, clip lists and manifests) uses the same format:

| You write | Meaning |
|---|---|
| `90`, `90.5` | Seconds, with up to 6 decimal places |
| `1:30`, `01:30.5` | Minutes and seconds |
| `00:01:30.500` or `00:01:30,500` | Hours, minutes, seconds and fractions (a comma also works as the decimal mark) |
| `1h2m3.5s`, `1m30s`, `90s`, `500ms` | Units: `h`, `m`, `s`, `ms`, largest first, each used once |
| `end` | The end of the video (end times only) |
| `+15`, `+1:00` | A duration rather than an end point (end times only) |
| `01:00:10:12` | SMPTE timecode: hours, minutes, seconds and frames (0.6.0) |
| `'00:09:59;28'` | Drop-frame timecode, at 29.97 and 59.94 fps only: a `;` before the frames, in quotes (0.6.0) |
| `1234f`, `+150f` | A frame number, counted from `0f`; with `+`, a length in frames (0.6.0) |

Negative times are not allowed. Time `0` is the first video frame.

Timecode and frame numbers count at the video's own frame rate. Timecode counts from the video's
start timecode, which cameras and editors often set to `01:00:00:00`. To count from somewhere
else, add `--start-timecode 01:00:00:00`, or `--start-timecode none` to count from
`00:00:00:00`. Write timecode in the same kind as the start timecode: with `;` when the video's
is drop-frame, with `:` otherwise (a mix is refused). The dry run shows what each one resolves
to:

```text
$ rmedia clip plain.mp4 -s 00:00:10:12 -e 500f --mode accurate --dry-run
#1   would write: /home/me/clips/plain_001_00-00-10.480_00-00-20.000.mp4
     from /home/me/plain.mp4  00:00:10.480 → 00:00:20.000  [accurate]
     as written: 00:00:10:12 (frame 262) → 500f (frame 500)
```

> **Note:** Shells treat `;` as the end of a command, so always quote drop-frame timecode:
> `-s '00:09:59;28'` (PowerShell and `cmd` too: `-s "00:09:59;28"`).

Use `--mode accurate` or `--mode smart` when the exact frame matters: fast mode starts at the
keyframe before the start.

## Cut One Clip

```bash
# From 1:30 to 2:00
rmedia clip game.mkv -s 1:30 -e 2:00

# 15 seconds starting at 90 s
rmedia clip game.mkv -s 90 -d 15

# From 12:00 to the end of the video
rmedia clip game.mkv -s 12:00
```

* `-s, --start TIME` is required (unless you use `-l`).
* `-e, --end TIME` sets the end. It also accepts `end`.
* `-d, --duration DURATION` sets the length instead. You can write `15` or `+15`.
* If you give neither `-e` nor `-d`, the clip runs to the end of the video.
* `-e` and `-d` cannot be used together.

If the end time is past the end of the video, rmedia cuts to the end and warns you:

```text
warning: end 00:01:30.000 is past the end of the video; clip ends at 00:01:00.000
```

Choose the mode with `--mode fast` (default), `--mode accurate` or `--mode smart`. See
[Fast mode and accurate mode](getting-started.md#fast-mode-and-accurate-mode).

### Make an Exact Clip Quickly With Smart Mode

`--mode smart` (0.4.0) cuts on the exact frames you chose but copies the middle of the clip, so
it is much quicker than accurate mode on a long clip:

```bash
rmedia clip match.mp4 -s 3.32 -e 20.72 --mode smart --dry-run   # see what will be copied
rmedia clip match.mp4 -s 3.32 -e 20.72 --mode smart
```

```text
✓ /home/me/clips/match_001_00-00-03.320_00-00-20.720.mp4  (smart, 92% copied)
```

When a video cannot be smart-cut, rmedia warns you and cuts it in accurate mode, and the clip
still succeeds:

```text
warning: open_001_00-00-01.320_00-00-06.720.mp4: smart cut not possible: the video has open GOPs (frames that depend on the previous GOP); cutting in accurate mode
✓ /home/me/clips/open_001_00-00-01.320_00-00-06.720.mp4  (accurate (smart fallback: open_gop))
```

To stop instead, add `--no-smart-fallback`: a reason found before anything runs then stops the
whole command (exit `3`), and a clip whose joins fail the final check is marked failed (exit
`1`). In a manifest, use `"mode": "smart"` and `"smart_fallback": false`, or the CSV columns
`mode` and `smart_fallback`. Smart mode does not apply to `--upscale` and `--gif`, which
re-encode every frame anyway.

What each reason means and what to do: [Smart cut not possible](troubleshooting.md#smart-cut-not-possible-reason-cutting-in-accurate-mode).

## Cut Many Clips From a Clip List

A clip list is a UTF-8 text file with one clip per line:

```text
# highlights for match 12
0:45          1:10   opening goal
00:03:15.250  +20    save
12:00,500     end
```

Each line is `START END [NAME]` or `START +DURATION [NAME]`:

* Fields are separated by spaces or a comma.
* `END` may be `end`.
* `NAME` is optional and is the rest of the line. It can contain spaces.
* A line that starts with `#` is a comment. A `#` with a space on each side starts a comment at the
  end of a line. A `#` inside a name, as in `goal #3`, is kept.
* In `12:00,500`, the comma is a decimal mark (a comma directly after `:SS` and followed by exactly
  3 digits).

Run it with `-l`:

```bash
rmedia clip game.mkv -l highlights.txt
```

`-l` cannot be combined with `-s`, `-e` or `-d`. The list applies to **every** input, so you can
use one list for several videos.

rmedia checks the whole list before it cuts anything. If any line is wrong, it reports the file and
line number, cuts nothing, and exits with code `3`:

```text
error: /home/me/bad.txt:1: invalid time "0:1x": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s
```

Times in a clip list may also be timecode or frame numbers (see [Write times](#write-times)).
`-l` also reads YouTube chapter text, EDLs and LosslessCut CSVs: see
[Cut by chapters or a cut list](#cut-by-chapters-or-a-cut-list).

Full format details: [File Formats Reference](../api/file-formats.md).

## Cut by Chapters or a Cut List

Added in 0.6.0. Cut points often exist already: as chapters inside the video, as the chapter list
in a YouTube description, as an EDL exported from a video editor, or as a LosslessCut project.
rmedia turns each into clips, so `--mode`, `--upscale`, `--gif`, `--fit`, `--name` and `-o` work
as usual. Preview with `--dry-run` first: every clip shows where it came from.

### Cut one clip per chapter

```bash
# every chapter, named after its title
rmedia clip talk.mkv --chapters

# chapters 2 and 4 to 6 only
rmedia clip talk.mkv --chapters-select 2,4-6

# the chapter called "Q&A", whatever its number
rmedia clip talk.mkv --chapters-title "q&a"
```

```text
$ rmedia clip talk.mkv --chapters-select 2,4 --mode accurate --dry-run
#1   would write: /home/me/clips/talk_002_Setup.mkv
     from /home/me/talk.mkv  00:00:02.000 → 00:00:04.000  [accurate]  chapter 2 "Setup"
#2   would write: /home/me/clips/talk_004_Outro.mkv
     from /home/me/talk.mkv  00:00:07.000 → 00:00:10.000  [accurate]  chapter 4 "Outro"
plan: 2 clips from talk.mkv (chapters)
2 clip(s) planned, 0 would be skipped. Nothing was written (dry run).
```

The number in the name is the chapter's number, so a selection keeps it. A video without
chapters is skipped with a warning. If no input has chapters, nothing is cut and rmedia exits with
code `5`.

### Use a YouTube chapter list

Save the chapter lines from the description to a text file:

```text
0:00 Intro
1:30 - Setup
[12:05] Result
```

```bash
rmedia clip stream.mp4 --list chapters.txt --list-kind youtube
```

Each chapter runs to the start of the next, and the last to the end of the video. Name the kind
with `--list-kind youtube`: rmedia never guesses it, and reads the file as a clip list otherwise.
It warns (and still cuts) when the list wouldn't work on YouTube: a first chapter after `0:00`,
fewer than 3 chapters, or one under 10 seconds.

### Use an EDL from a video editor

Export the timeline from your editor as a CMX3600 EDL, then:

```bash
rmedia clip plain.mp4 --list cuts.edl --mode accurate --dry-run
```

```text
#2   would write: /home/me/clips/plain_002_plain.mp4
     from /home/me/plain.mp4  00:00:08.320 → 00:00:08.720  [accurate]  /home/me/cuts.edl:6 event 002  dissolve 10
     as written: 00:00:08:08 (frame 208) → 00:00:08:18 (frame 218)
plan: 2 clips from plain.mp4 (cuts.edl, FCM NON-DROP FRAME)
skipped: /home/me/cuts.edl:9 event 003: EDL_AUDIO_ONLY (audio only)
```

(Shortened: clip 1 and one skipped line are left out.) Each clip is named after its
`FROM CLIP NAME`, here the source file itself.

* Each video event becomes a clip over its source in and out points. Audio-only events, black,
  bars and other events with nothing to cut are skipped with the reason.
* A dissolve or wipe is cut as the incoming shot, without the effect, and marked `dissolve 10`.
* An EDL's times are the video's own timecode. If every event falls outside the video, the editor
  probably gave it the start `01:00:00:00`: add `--start-timecode 01:00:00:00`.
* If the EDL cuts several sources, rmedia keeps the events named like the video. To choose
  another, add `--edl-source NAME` with a name the error message lists.

### Use a LosslessCut project

Export the segments from LosslessCut as a CSV file, then:

```bash
rmedia clip match.mp4 --list segments.csv
```

rmedia recognises LosslessCut's `Start,End,Name` header. A segment without an end runs to the end
of the video. For a CSV of frame numbers, add `--list-kind losslesscut-frames`.

### In a batch manifest

A manifest video can name its chapters or a cut list instead of clips:

```json
{"version":1,"videos":[
  {"input":"talk.mkv","chapters":"all"},
  {"input":"interview.mov","cut_list":{"path":"cuts.edl"},"start_timecode":"01:00:00:00"}]}
```

See [File Formats › Cut lists in manifests](../api/file-formats.md#cut-lists-in-manifests).

## Cut Clips From Every Video in a Folder

Give a folder instead of a file. rmedia searches it and its sub-folders for real videos and applies
the same clip, or clip list, to each one:

```bash
rmedia clip ~/Videos/matches -l intro.txt
rmedia clip ~/Videos/matches -s 0 -d 10
```

While it searches, rmedia prints a summary such as:

```text
found 2 video(s) in 1 folder(s), 1 file(s) rejected
```

You can mix files and folders. A video reached twice (for example, as a file and through its
folder) is clipped only once.

To control the search, use the same options as `rmedia scan`. See
[Find videos in folders](#find-videos-in-folders).

### Re-runs do not pick up your own clips

* Without `-o`, rmedia writes into a `clips` folder next to each video, and skips every folder named
  `clips` when it searches. It tells you when it does this:

  ```text
  note: skipped 1 folder(s) named "clips" (rmedia's default output folder); pass such a folder directly to use its videos as sources
  ```

* With `-o`, rmedia skips the output folder. The output folder cannot be one of the folders you are
  searching. If it is, rmedia stops with an error that suggests a sub-folder. See
  [The output folder is also a scanned input folder](troubleshooting.md#the-output-folder--is-also-a-scanned-input-folder).

### Many videos into one output folder

When you clip more than one video **and** give `-o`, each video's clips go into their own sub-folder
named after the video:

```text
out/a/a_001_00-00-00.000_00-00-02.000.mp4
out/b/b_001_00-00-00.000_00-00-02.000.ts
```

This happens only when you have not set `--name` yourself.

## Find Videos in Folders

`rmedia scan` lists the real videos in one or more folders:

```bash
rmedia scan ~/Videos
```

Each line shows duration, resolution, frame rate, codec, size and path. A summary goes to the error
output (stderr):

```text
00:01:00.000   1280x720   25.00  h264      21.1 MB  /home/me/Videos/a.mp4
00:00:30.023    640x360   25.00  h264       3.3 MB  /home/me/Videos/sub/b.ts
2 video(s), 1 rejected (-v lists them); skipped 1 hidden, 1 temp, 0 symlink, 0 excluded, 0 online-only (0.0 s)
```

Add `-v` to list each rejected file and the reason.

### Search options

These work with `rmedia scan` and with folder inputs to `rmedia clip`.

| Option | Effect |
|---|---|
| `--no-recursive` | Only the top level of each folder. |
| `--max-depth N` | At most N levels deep (`1` = top level only). |
| `--include GLOB` | Only paths that match, relative to the folder, for example `"*.mp4"`. Can be repeated. |
| `--exclude GLOB` | Skip paths that match, for example `"**/drafts/**"`. Can be repeated. |
| `--hidden` | Include hidden files and folders. |
| `--follow-symlinks` | Follow symbolic links (loops are detected). |

Patterns are not case-sensitive on any platform. Quote them so that your shell does not expand them.

The search always skips partial downloads and temporary files, system and trash folders, and files
that the video engine cannot read or that have no video stream. On Windows it also skips online-only
cloud files.

## Pipe a Video List Into `clip`

`--inputs-from FILE` reads extra inputs from a file, one path per line. Use `-` to read from
standard input. This lets you combine `scan` with `clip`:

```bash
rmedia scan ~/Videos --include '*.mp4' --paths | rmedia clip --inputs-from - -s 0 -d 10
```

* `scan --paths` prints only the paths, one per line. It skips, with a warning, any path that
  cannot be listed safely one per line (a name containing a line break, or one that is not valid
  UTF-8).
* In the input file, empty lines and lines that start with `#` are ignored. To use a file whose
  name starts with `#`, write `./#name`.
* Relative paths are resolved from the folder of the list file, or from the current folder when
  reading standard input.

## Run a Batch Manifest

A manifest describes many videos and their clips in one file. Use JSON for full control or CSV for
a spreadsheet-friendly format.

**JSON:**

```json
{ "version": 1,
  "defaults": { "mode": "fast", "output_dir": "clips" },
  "videos": [
    { "input": "match12.mkv", "clips": [ { "start": "0:45", "end": "1:10", "name": "goal" } ] },
    { "input": "match13.mp4", "options": { "mode": "accurate" },
      "clips": [ { "start": 30, "duration": 12.5 }, { "start": "12:00", "end": "end" } ] } ] }
```

**CSV** (header row required, one row per clip):

```csv
input,start,end,duration,name,mode,output
match12.mkv,0:45,1:10,,goal,,
match13.mp4,30,,12.5,,accurate,
```

Run it:

```bash
rmedia batch jobs.json
rmedia batch jobs.csv
```

* The file must end in `.json` or `.csv`.
* Relative paths in the manifest are relative to the manifest file's folder.
* Options are applied in this order, with later ones winning: built-in defaults, then command-line
  options, then the manifest `defaults`, then the options for a video, then the options for a clip.
  Command-line options such as `--mode`, `-o`, `--name`, `--container` and `--on-exists` therefore
  only fill in what the manifest leaves open.
* If a video in the manifest does not exist, rmedia stops before cutting anything (exit code `3`).
  To skip missing videos and run the rest, add `--continue-on-missing`. rmedia then prints a warning
  for each one, for example:

  ```text
  warning: /home/me/jobs.json:videos[1].input: /home/me/missing.mp4 not found; skipping its 1 clip(s)
  ```

The desktop app's **Export…** button produces a manifest that you can run this way. Full format
details: [File Formats Reference](../api/file-formats.md).

## Preview a Run Without Writing Anything

Add `--dry-run` to `clip` or `batch`. rmedia checks everything and shows what it would do, but writes
nothing:

```text
#1   would write: /home/me/clips/game_001_opening goal.mp4
     from /home/me/game.mp4  00:00:05.000 → 00:00:10.000  [fast]
     fast mode starts at the keyframe at 00:00:04.000 (00:00:01.000 early)
#2   would write: /home/me/clips/game_002_save.mp4
     from /home/me/game.mp4  00:00:20.000 → 00:00:23.000  [fast]
2 clip(s) planned, 0 would be skipped. Nothing was written (dry run).
```

A dry run shows:

* each output path;
* clips that would be skipped, and why;
* in fast mode, the keyframe each clip will start on;
* warnings (for example, a format change or dropped subtitles).

Add `-v` to also see the exact FFmpeg command for each clip.

## Get Machine-Readable Output

Add `--json` to make standard output contain only JSON:

| Command | Output |
|---|---|
| `clip`/`batch --dry-run --json` | One JSON document: the plan |
| `clip`/`batch --json` | One JSON event per line (NDJSON) while running, ending with a summary |
| `scan --json` | One JSON document |
| `doctor --json` | One JSON document |

```bash
rmedia batch jobs.csv --dry-run --json > plan.json
rmedia batch jobs.csv --json > run.ndjson
```

Warnings and errors still go to the error output (stderr), so standard output stays valid JSON.
Every document includes `"schema": 1`. Times are in seconds. For the full structure, see the
[JSON Output Reference](../api/json-output.md).

## Name Output Files

By default, clips are saved in a `clips` folder next to each source. Use `-o DIR` to choose another
folder. rmedia creates it if needed.

The default file name pattern is `{source}_{index:03}_{name-or-range}.{ext}`. Use `--name` to
change it:

| Placeholder | Becomes |
|---|---|
| `{source}` | The source file name without its extension |
| `{index}` | The clip number within its source, starting at 1 |
| `{index:03}` | The clip number padded with zeros to the width given (1–9 digits), for example `007` |
| `{name}` | The clip name (empty if the clip has none) |
| `{name-or-start}` | The clip name, or the start time if the clip has none |
| `{name-or-range}` | The clip name, or `start_end` if the clip has none |
| `{start}`, `{end}` | Start or end time, written as `HH-MM-SS.mmm` (safe in file names) |
| `{range}` | `{start}_{end}` |
| `{ext}` | The output extension |

Examples:

```bash
rmedia clip game.mkv -l highlights.txt --name '{name-or-start}.{ext}'
rmedia clip game.mkv -l highlights.txt --name '{source}/{index:02}-{range}.{ext}'
```

* A `/` in the pattern creates a sub-folder inside the output folder.
* The pattern must give a relative path. Empty parts, `.` and `..` are not allowed.
* Characters that are not allowed in file names on Windows or Linux (`< > : " / \ | ? *` and
  control characters) are replaced with `_`. Reserved Windows names such as `CON` get a leading `_`.
  Very long names are shortened.
* An unknown placeholder is an error, for example
  `unknown placeholder {foo} in name template "{foo}.{ext}"`.

### Change the output format

`--container EXT` sets the output format, for example `--container mp4` or `--container mkv`. By
default the output uses the same format as the source. In accurate mode, formats that cannot be
re-encoded in place (such as AVI) are written as MP4, with a warning.

## Choose What Happens When a File Already Exists

`--on-exists` decides what to do when an output file is already there:

| Value | Effect |
|---|---|
| `skip` (default) | Leave the existing file and skip the clip. The clip is reported as `skipped: output already exists`. |
| `rename` | Save the new clip as `name_1.ext`, `name_2.ext`, and so on. |
| `overwrite` | Replace the existing file. rmedia warns `existing output will be replaced`. |

rmedia never overwrites a **source** video, whatever you choose. If two clips in the same run would
get the same name, rmedia stops before cutting and asks you to add `{index}` to the pattern or use
`--on-exists rename`.

## Choose Audio and Subtitle Streams

By default, rmedia keeps all video, audio and subtitle streams.

| Option | Effect |
|---|---|
| `--no-audio` | Remove all audio. |
| `--audio 1,2` | Keep only these audio tracks. Tracks are numbered from 1, in the order they appear in the source. |
| `--no-subs` | Remove subtitles. |

```bash
# Keep only the second audio track (for example, commentary)
rmedia clip game.mkv -s 1:30 -e 2:00 --audio 2
```

If a track does not exist, rmedia stops with an error such as
`audio track 2 does not exist (source has 1)`.

Some formats cannot store some subtitles. rmedia drops those subtitles and warns you (for example
`1 subtitle stream(s) cannot be stored in .ts; dropped`):

* MKV keeps all subtitles.
* MP4, M4V and MOV keep text subtitles, converted to the MP4 text format. Image-based subtitles
  are dropped.
* WebM keeps text subtitles, converted to WebVTT. Image-based subtitles are dropped.
* Other formats (such as TS and AVI) drop all subtitles.

Cover art and data streams are never copied.

## Control Speed and Output Detail

| Option | Effect |
|---|---|
| `-j, --jobs N` | Cut N clips at the same time (1–64). Default: half the processor cores, from 1 to 4. |
| `-v, --verbose` | More detail: FFmpeg commands in dry runs, FFmpeg's error output for failed clips, and rejected files for `scan`. |
| `-q, --quiet` | Only errors and the final summary. |
| `--ffmpeg PATH`, `--ffprobe PATH` | Use a specific FFmpeg/FFprobe instead of the bundled one or the one on `PATH`. |

The engine can also be set with the environment variables `RMEDIA_FFMPEG` and `RMEDIA_FFPROBE`.

## Cancel a Run

Press `Ctrl-C` once to cancel cleanly. rmedia prints:

```text
cancelling… (press Ctrl-C again to quit immediately)
```

It then stops the clips in progress, removes their temporary files, prints the summary and exits
with code `130`. Finished clips are kept. This also works before anything has started, for
example while rmedia is still reading a large folder or planning.

Press `Ctrl-C` a second time to quit immediately. rmedia tries to remove temporary files first. Any it
cannot remove (for example, files that are still locked on Windows) are cleaned up the next time
rmedia runs.

`Ctrl-C` also cancels a running `scan`.

## Check the Exit Code

| Code | Meaning |
|---|---|
| `0` | Every clip succeeded or was skipped. |
| `1` | At least one clip failed or was cancelled. The others completed. |
| `2` | Usage error (for example, an unknown option, or `-l` together with `-s`). |
| `3` | Invalid input. Nothing was cut. |
| `4` | The video engine is missing, too old, or lacks an encoder that accurate mode needs. |
| `5` | `--chapters` was given and no input has chapters. Nothing was cut. (0.6.0) |
| `130` | The run was cancelled with `Ctrl-C`. |

A skipped clip (for example, because its output already exists) does not make the exit code
non-zero.

```bash
rmedia batch jobs.json || echo "rmedia exited with $?"
```

## Make Videos Phone-Ready

> **Availability:** `rmedia upscale` is in development (0.2.0, branch `002-mobile-upscale`)
> and is not in the 0.1.0 packages. Smart reframe, the GPU and AI tiers, `clip --upscale`,
> manifest upscaling and the desktop upscale view exist there. See the [Roadmap](../roadmap.md).

`rmedia upscale` scales each video to the screen size of a phone and re-encodes it, so it fills
the screen without black bars. Each video is processed whole. To upscale only a part of a video,
add `--upscale` to `rmedia clip` (it cuts and upscales in one pass), or list the clips in a
manifest with an `upscale` object:

```bash
rmedia clip game.mp4 -s 1:10 -e 1:40 --upscale --preset reddit-916
rmedia batch phone.json --preset reddit-916   # fills videos the manifest upscales
```

```bash
# the default preset (phone-fill, 1080x2340)
rmedia upscale game.mp4

# a folder, for Reddit's full-screen player
rmedia upscale ~/Videos/clips --preset reddit-916 -o ~/Videos/reddit

# see what would happen, with an estimate of size and time
rmedia upscale game.mp4 --dry-run
```

Results are written to an `upscaled/` folder next to each source (or the `-o` folder), named
`{source}_{preset}.mp4`, for example `game_phone-fill.mp4`. Outputs are always `.mp4`. rmedia never
changes the source, and an existing output is skipped unless you pass `--on-exists`.

### Choose a Preset

```bash
rmedia upscale --list-presets
```

| Preset | Size | Codec | For |
|---|---|---|---|
| `phone-fill` (default) | 1080x2340 | HEVC | iPhone 15 to 18, Galaxy S22 to S26, Pixel 8 to 11 |
| `phone-fill-hd` | 1440x3120 | HEVC | 1440p phones |
| `pixel-tall` | 1080x2400 | HEVC | Pixel and tall 20:9 Android phones |
| `reddit-916` | 1080x1920 | H.264 | Reddit full-screen player |
| `reddit-feed-45` | 1080x1350 | H.264 | Reddit feed |
| `fold-inner` | 1080x1200 | HEVC | Foldable inner screens |
| `duo` | 1080x1566 | HEVC | iPhone Duo |

You can add your own presets as JSON files in the `presets` folder of the config directory (see
[Configuration](../administration/configuration.md#file-locations)). `--list-presets` prints a
warning for any file it ignores.

### Choose How the Picture Fills the Screen

| `--reframe` | Result |
|---|---|
| `blur` | The whole frame, centred over a blurred copy of itself |
| `center` | The middle of the frame, cropped to fit |
| `smart` (default) | Follow the faces: a crop that pans smoothly and jumps only at scene cuts. Where no face fits (none found, or people too far apart), that part shows the whole frame over the blurred background |

Smart reframe needs the face model (see [Troubleshooting](troubleshooting.md#face-model-not-found-using-blurred-background)).
A dry run analyses the video and shows the shots and the blurred ranges; `--crop-path FILE`
writes the crop position of every frame as JSON. `--motion calm|normal|fast` sets how quickly the
crop may follow. The analysis is cached, so the render that follows a dry run reuses it.

### Other Options

- `--hdr sdr` (default) converts HDR videos to standard range. `--hdr keep` keeps HDR on presets that
  support it; it stops with an error on other presets. HDR mastering metadata is not carried over.
- `--crf N` overrides the preset's quality (lower is better and bigger).
- `--tier auto|cpu|gpu|ai` selects the quality tier. `auto` (the default) uses the GPU tier when
  `rmedia doctor` found a usable Vulkan GPU that is at least as fast as the CPU, and the CPU tier
  otherwise; the dry run says which and why. If an automatic GPU job fails, it is retried once on
  the CPU with a warning, and the GPU is not chosen again until the next check
  (`rmedia doctor --recheck`). A forced `--tier gpu` never falls back. The CPU and GPU tiers give
  the same quality; the GPU tier is only about speed.
- `--tier ai` uses the AI upscaler (Real-ESRGAN), which recovers more detail from very
  low-quality sources. It needs a graphics card that passed the AI self-test: `rmedia doctor`
  shows `tier: ai yes` when a 60-second 480p video is predicted to take 10 minutes or less, and
  otherwise says how long it would take. `auto` never picks AI by itself; the dry run suggests it
  for sources under 720p. A forced AI job never falls back, and a clip predicted to take more
  than ten times its own length gets a "too slow: estimated N min" warning. The AI tier makes
  standard-range (SDR) output only, so `--hdr keep` cannot be combined with it.
- Folder scanning options, `-o`, `--name` (also `{preset}`), `--on-exists`, `--no-audio`,
  `--audio`, `--no-subs`, `-j`, `--dry-run` and `--json` work as for `clip`. There is no `--mode`.

### Warnings

- Reddit presets warn when the predicted size or the duration would exceed Reddit's limit.
- rmedia warns when the output folder has less free space than the outputs need.
- A source already at least as big as the preset is not enlarged.

Press Ctrl-C to cancel; no partial file is left. Details:
[CLI Reference](../api/cli-reference.md#rmedia-upscale).

## Make GIFs for Reddit

> **In development (0.3.0):** `rmedia gif` is not in the 0.1.0 or 0.2.0 packages.

```bash
rmedia gif video.mp4                              # a GIF that fits a Reddit post
rmedia gif -s 1:05 -e 1:12 --target reddit-comment video.mp4
rmedia gif --format mp4 video.mp4                 # a silent looping MP4, much smaller
rmedia gif --shape 9:16 video.mp4                 # upright, following faces
rmedia gif --dry-run video.mp4                    # predict the size, write nothing
```

Each GIF is saved in a `gifs` folder next to the video, named `{source}_{target}.gif` (for
example `video_reddit-post.gif`). When `-s`, `-e` or `-d` select part of the video, the name also
has the clip number and range, for example `video_001_00-01-05.000_00-01-12.000_reddit-comment.gif`.
The source is never changed.

### Choose a Target

A target sets the size budget and the starting look. List them with `rmedia gif --list-targets`.

| Target | Aim / limit | For |
|---|---|---|
| `reddit-post` (default) | 8 MB / 100 MB | GIFs in posts |
| `reddit-comment` | 3 MB / 8 MB | GIFs in comments |
| `max-quality` | no budget | The best picture; uses gifski when it is installed |
| `flat-ui` | no budget | Screen recordings, text and UI (64 colours, no dither) |

The 100 MB limit for post GIFs was confirmed by a real Reddit upload (2026-11-23). The 8 MB aim
keeps GIFs quick to load in the feed; raise it with `--budget` if you want a larger file.

> **Unverified:** `reddit-comment`'s limits are estimates; no source states Reddit's comment GIF
> limit. Check Reddit's Help Center before relying on them, and set your own with `--budget` and
> `--hard-limit`.

### Fit a Size

rmedia lowers the least visible settings first until the GIF fits: compression, dithering,
colours, frame rate, and only then the width. It needs at most nine encodes, and the summary
lists what it lowered. When nothing fits even at the lowest settings, the job fails with
`BUDGET_UNREACHABLE` and says how many seconds would fit; `--allow-trim` keeps that part instead.
`--budget none` turns the search off.

### Reddit MP4

Reddit turns uploaded GIFs into video anyway. `--format mp4` writes that video yourself: a silent,
looping H.264 file that is usually five or more times smaller than the GIF at a better picture.
For posts, it is the better choice; a dry run for `reddit-post` says how big the MP4 would be.

### Clip and GIF Together

```bash
rmedia clip -s 10 -e 16 --gif --target reddit-comment video.mp4
rmedia clip -l clips.txt --gif video.mp4          # one GIF per clip
rmedia batch --gif jobs.json                      # every clip of a manifest as a GIF
```

Manifests can also set GIF options per clip (a `gif` block in JSON, `gif_*` columns in CSV). See
[File Formats › GIFs in Manifests](../api/file-formats.md#gifs-in-manifests).

### Optional Engines

Two separate programs improve the result when rmedia finds them: **gifsicle** shrinks the GIF
further, and **gifski** makes the best-looking GIFs (`max-quality`). Without them, everything
still works with the built-in engine. `rmedia doctor` lists both. All flags:
[CLI Reference › rmedia gif](../api/cli-reference.md#rmedia-gif).

## Fit a Reddit Video

New in 0.5.0. `--fit` makes an MP4 with sound that Reddit accepts: never larger than the size
cap and never longer than the length limit. rmedia picks the bitrate from the length, checks the
file's size before saving it, and encodes it again lower if it is over.

```bash
rmedia clip -s 10:00 -e 13:00 --fit reddit-video talk.mp4          # Reddit's limits: 1 GB, 15 min
rmedia clip -s 10:00 -e 13:00 --fit reddit-video --fit-max-size 100MB talk.mp4
rmedia clip -s 0 -e 20:00 --fit reddit-video --fit-allow-trim talk.mp4   # keeps the first 15:00
rmedia upscale --preset reddit-916 --fit reddit-video talk.mp4     # upright, and within the cap
rmedia clip -s 10:00 -e 13:00 --fit reddit-video --dry-run talk.mp4      # predict, write nothing
```

The clip is saved in the usual `clips` folder as an `.mp4`. The source is never changed.

### What rmedia does

- **A small clip under a large cap** is encoded once at good quality; rmedia does not pad it to
  fill the cap.
- **A clip that the cap limits** is encoded in two passes to use nearly all of it (95–99%).
- **When the cap is too small for full size**, the picture is made smaller (1920 → 1440 → 1080
  px wide …), never below 480 px on the short side. The picture is never enlarged.
- **When it cannot fit even then**, rmedia refuses the clip and says the smallest size that would
  work. `--fit-allow-trim` keeps the part that fits instead.
- **A range longer than the limit** is refused (`the range (20:00) is longer than reddit-video
  allows (15:00)`), or with `--fit-allow-trim` cut to the limit. The limit counts whole frames,
  so the file never plays longer than it (at 29.97 fps a 10 s limit keeps 9.977 s). A trimmed
  clip keeps the name of the range you asked for.

The result line shows how much of the cap was used, and any setting that was lowered:

```text
$ rmedia clip -s 0 -e 25 --fit reddit-video --fit-max-size 5MB talk.mp4
warning: talk_001_00-00-00.000_00-00-25.000.mp4: size lowered 1920x1080 → 1440x810 to fit reddit-video
✓ /home/me/clips/talk_001_00-00-00.000_00-00-25.000.mp4  4.9 MB of 5.0 MB (98%) · 1440x810 · 2 passes
```

### Choose a target

`rmedia clip --list-fit-targets` lists the targets. The built-in `reddit-video` uses Reddit's
limits (1 GB, 15 minutes), verified with a real upload on 2026-11-23.

> **Note:** Reddit doesn't allow video posts in 18+ (NSFW, adult) or private communities. Post a
> `reddit-video` output to other communities or your profile.

For a stricter rule, such as a subreddit's size or length limit, either lower the limits for one
run (`--fit-max-size 50MB --fit-max-length 5:00`) or save a target file in the
`video-targets` folder of your settings folder ([File Formats › Video target
files](../api/file-formats.md#video-target-files-video-targetsjson)), then use `--fit <its id>`.

### In a batch

Add `"fit": {"target": "reddit-video"}` to a manifest's `defaults`, a video or a clip, or the
`fit` CSV column, or run `rmedia batch --fit reddit-video jobs.json` to fit every clip
([File Formats › Fit in manifests](../api/file-formats.md#fit-in-manifests)).

`--fit` cannot be combined with `--gif`. Smart and fast mode do not apply: a fitted clip is
always re-encoded and cut to the exact frame.

## Check the Video Engine

```bash
rmedia doctor
rmedia doctor --json
```

`doctor` shows which FFmpeg and FFprobe programs rmedia uses and where they came from, their
version, whether the encoders that accurate mode and upscaling need are present (including
`libx265`), whether the filters that upscaling needs are present (`filters:` line), and which
formats accurate mode can write. It exits with code `0` when the status is `ready` and `4` when it is not. rmedia looks for
the engine in this order:

1. `--ffmpeg` / `--ffprobe`;
2. the `RMEDIA_FFMPEG` / `RMEDIA_FFPROBE` environment variables;
3. the bundled `rmedia-ffmpeg` / `rmedia-ffprobe` next to the `rmedia` program;
4. `ffmpeg` / `ffprobe` on your `PATH`.

FFmpeg 6.0 or newer is required.

## Troubleshooting

| Symptom | See |
|---|---|
| Exit code `4`, `… not found: not bundled with rmedia and not on PATH` | [Video engine missing or too old](troubleshooting.md#video-engine-missing-or-too-old) |
| The clip starts before the time you chose | [The clip starts before the time I chose](troubleshooting.md#the-clip-starts-before-the-time-i-chose-fast-mode) |
| `no keyframe found before …` | [No keyframe found](troubleshooting.md#no-keyframe-found-before--use---mode-accurate-for-this-clip) |
| `smart cut not possible: …` | [Smart cut not possible](troubleshooting.md#smart-cut-not-possible-reason-cutting-in-accurate-mode) |
| `skipped: output already exists` | [Output already exists](troubleshooting.md#skipped-output-already-exists) |
| `no input videos (folders contained no videos)` | [No input videos](troubleshooting.md#no-input-videos-folders-contained-no-videos) |
| `face model not found`, `the gpu tier is not available`, or other `rmedia upscale` messages | [Upscaling](troubleshooting.md#upscaling) |
| `BUDGET_UNREACHABLE`, `ENGINE_FALLBACK`, or other `rmedia gif` messages | [GIF Export](troubleshooting.md#gif-export) |
| Warnings about subtitles, high bit depth, or `.mp4` instead | [Warnings](troubleshooting.md#warnings-that-do-not-stop-the-clip) |

## Related Information

* [Getting Started](getting-started.md)
* [Desktop App Guide](desktop-guide.md)
* [Troubleshooting](troubleshooting.md)
* [CLI Reference](../api/cli-reference.md)
* [File Formats Reference](../api/file-formats.md)
* [JSON Output Reference](../api/json-output.md)
