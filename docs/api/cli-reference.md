# `rmedia` CLI Reference

This page documents every command and flag of the `rmedia` command-line tool, version 0.1.0, plus
the upscaling of feature 002 (`rmedia upscale`, `clip --upscale`, `doctor --recheck`; 0.2.0
release candidate) and the GIF export of feature 003 (`rmedia gif`, `clip --gif`, `batch --gif`;
0.3.0 in development), the smart cut of 004, the `--fit` of 005, and the cut lists of 006
(`--chapters`, `--list-kind`, `--edl-source`, `--start-timecode`, timecode and frame numbers;
0.6.0 in development).
Flags come from the clap definitions in `crates/rmedia-cli/src/main.rs`. Behaviour comes from
`crates/rmedia-cli/src/commands/*.rs`. The `--help` text below was re-captured on 2026-10-26 from
`target/debug/rmedia` built from `main` (`main.rs` last changed in `f4729ec`); `clip --help` was
re-captured on 2026-12-11 (`386f0bc`).

Related: [File Formats](file-formats.md) · [JSON Output](json-output.md) ·
[Architecture Overview](../architecture/overview.md).

## Output Discipline

- Results go to **stdout**. Progress bars, warnings and errors go to **stderr**.
- With `--json`, stdout carries only JSON documents ([JSON Output](json-output.md)).
- `--continue-on-missing` warnings always go to stderr, even with `--json`.
- Text that comes from media or file names is stripped of control characters before printing
  (`render::clean`).

## Global Options

Global options are accepted before or after the subcommand.

```text
$ rmedia --help
Cut clips from videos and make them phone-ready: upscaled and reframed for portrait screens.

Usage: rmedia [OPTIONS] <COMMAND>

Commands:
  clip     Cut clips from each input video: one with -s/-e/-d, or many with -l LIST
  upscale  Make videos phone-ready: upscale and reframe to a device preset (default 1080x2340)
  batch    Run a batch manifest (.json or .csv) listing many videos and their clips
  scan     Find the videos in folders (recursively) and list them
  doctor   Show the video engine in use and its capabilities
  gif      Make GIFs for Reddit that fit a size target (default: a Reddit post, 720 px, 15 fps)
  help     Print this message or the help of the given subcommand(s)

Options:
      --ffmpeg <PATH>    Path to the ffmpeg executable (default: $RMEDIA_FFMPEG, then bundled, then PATH)
      --ffprobe <PATH>   Path to the ffprobe executable (default: $RMEDIA_FFPROBE, then bundled, then PATH)
      --gifsicle <PATH>  Path to gifsicle, the optional GIF optimiser (default: the gifsicle_path setting, $RMEDIA_GIFSICLE, then bundled, then PATH)
      --gifski <PATH>    Path to gifski, the optional best-quality GIF engine (default: the gifski_path setting, $RMEDIA_GIFSKI, then bundled, then PATH)
  -v, --verbose...       More detail (show ffmpeg commands with -v)
  -q, --quiet            Only print errors and the final summary
  -h, --help             Print help
  -V, --version          Print version
```

| Flag | Effect |
|---|---|
| `--ffmpeg PATH`, `--ffprobe PATH` | Use this engine. The path must exist. Reported with source `config`. |
| `--gifsicle PATH`, `--gifski PATH` | Use this optional GIF engine (0.3.0). See [GIF Engine Lookup Order](#gif-engine-lookup-order). |
| `-v`, `--verbose` (repeatable) | Dry runs print the exact ffmpeg command per job. `scan` lists rejected files. Failed jobs print ffmpeg's stderr tail. Log messages from the core: `-v` adds `info:` lines, `-vv` `debug:` lines (0.3.0; see [Configuration › Logging](../administration/configuration.md#logging)). |
| `-q`, `--quiet` | Hides progress bars, plan warnings and core `warning:` lines; errors and the final summary still print |
| `-V`, `--version` | Prints `rmedia <version>`, the workspace version (`rmedia 0.2.0` on `main` today; `rmedia 0.1.0` in the 0.1.0 build) |

### Engine Lookup Order

`tools::locate` searches in this order (`crates/rmedia-core/src/tools.rs`):

1. `--ffmpeg` / `--ffprobe`.
2. The environment variables `RMEDIA_FFMPEG` / `RMEDIA_FFPROBE`.
3. `rmedia-ffmpeg[.exe]` / `rmedia-ffprobe[.exe]` in the same folder as the running executable.
4. `ffmpeg` / `ffprobe` on `PATH`.

The ffmpeg version must be 6.0 or later; git or nightly version strings are accepted. Otherwise
the command fails with `ENGINE_MISSING` (exit 4).

## `rmedia clip`

Cuts one clip (`-s` with optional `-e` or `-d`) or every clip in a clip list (`-l`) from each
input video. Inputs may be files, folders (scanned for videos) and paths read with
`--inputs-from`.

```text
$ rmedia clip --help
Cut clips from each input video: one with -s/-e/-d, or many with -l LIST

Usage: rmedia clip [OPTIONS] [INPUT]...

Arguments:
  [INPUT]...  Input video files and/or folders (folders are scanned for videos)

Options:
      --ffmpeg <PATH>              Path to the ffmpeg executable (default: $RMEDIA_FFMPEG, then bundled, then PATH)
      --inputs-from <FILE>         Read more inputs from a file (one path per line), or "-" for stdin
      --ffprobe <PATH>             Path to the ffprobe executable (default: $RMEDIA_FFPROBE, then bundled, then PATH)
      --list-fit-targets           List the video targets for --fit and exit; with --json, as JSON
      --gifsicle <PATH>            Path to gifsicle, the optional GIF optimiser (default: the gifsicle_path setting, $RMEDIA_GIFSICLE, then bundled, then PATH)
      --no-recursive               Only look at the top level of each folder
      --gifski <PATH>              Path to gifski, the optional best-quality GIF engine (default: the gifski_path setting, $RMEDIA_GIFSKI, then bundled, then PATH)
      --max-depth <N>              Maximum folder depth (1 = top level only)
      --include <GLOB>             Only include matching paths (glob, relative to the folder; repeatable), e.g. "*.mp4"
  -v, --verbose...                 More detail (show ffmpeg commands with -v)
      --exclude <GLOB>             Exclude matching paths (glob; repeatable), e.g. "**/drafts/**"
  -q, --quiet                      Only print errors and the final summary
      --hidden                     Include hidden files and folders
      --follow-symlinks            Follow symbolic links (loops are detected)
  -s, --start <TIME>               Clip start: 90, 1:30, 00:01:30.500, 1m30s, timecode 00:01:30:12 (drop-frame: '00:01:30;12', quoted), or a frame number 2262f …
  -l, --list <FILE>                Clip list file: one clip per line, "START END|+DURATION [NAME]" (applied to every input)
      --list-kind <KIND>           What --list holds [default: auto: an .edl file, or one starting with TITLE:, FCM: or an event line, is an EDL; LosslessCut's Start,End,Name header is losslesscut; anything else is a clip list]. YouTube chapter text and LosslessCut frame lists are never guessed [possible values: auto, clips, youtube, edl, losslesscut, losslesscut-frames]
      --edl-source <NAME>          The EDL source to cut: a clip, file or reel name in the EDL (needs an EDL --list)
      --chapters                   One clip per embedded chapter, named after its title ({index} is the chapter number). A video without chapters is skipped; if none has any, nothing is cut (exit 5)
      --chapters-select <SEL>      Only these chapters: 1-based numbers and ranges, like 2,4-6. Implies --chapters
      --chapters-title <TITLE>     Only the chapters with this title (exact, any case; repeatable). Implies --chapters
  -e, --end <TIME>                 Clip end (a time, or "end"). Defaults to the end of the video
  -d, --duration <DURATION>        Clip length instead of an end time: 15, +15, 1:00 …
      --mode <MODE>                fast = no re-encode, starts at the keyframe before START; accurate = frame-exact re-encode; smart = frame-exact, copying whole GOPs and re-encoding only the ends (H.264 in mp4, mov, mkv or ts; other sources are cut in accurate mode) [default: fast] [possible values: fast, accurate, smart]
      --no-smart-fallback          With --mode smart: fail a job that cannot be smart-cut instead of cutting it in accurate mode
      --upscale                    Also upscale every clip for phones, in the same pass (feature 002; see `rmedia upscale`)
      --preset <ID>                Device preset (see `upscale --list-presets`) [default: phone-fill]
      --reframe <REFRAME>          How to fill a screen of a different shape: follow the subject, crop the centre, or show the whole frame over a blurred background [default: smart] [possible values: smart, center, blur]
      --tier <TIER>                Quality tier: chosen for this machine (auto) or forced [default: auto] [possible values: auto, cpu, gpu, ai]
      --hdr <HDR>                  HDR sources: convert to standard range (sdr) or keep HDR (HDR-capable presets only) [default: sdr] [possible values: sdr, keep]
      --motion <MOTION>            Smart-reframe camera speed [default: normal] [possible values: calm, normal, fast]
      --crf <N>                    Override the preset's quality (CRF, lower = better and bigger)
      --gif                        Make every clip a GIF (or Reddit MP4) instead (feature 003; see `rmedia gif`)
      --target <ID>                GIF target (see `gif --list-targets`) [default: reddit-post]
      --format <FORMAT>            Output format [default: gif] [possible values: gif, mp4]
      --width <N>                  Output width in pixels; never above the source's [default: the target's]
      --fps <N>                    Frames per second, at most 50 for a GIF [default: the target's]
      --colors <N>                 Palette size, 2 to 256 (built-in engine) [default: the target's]
      --dither <MODE>              Dithering: none, bayer, bayer:0..5, floyd-steinberg or sierra [default: the target's]
      --lossy <N>                  gifsicle lossy compression, 0 to 200 (needs gifsicle) [default: the target's]
      --loop <N>                   How many times it plays: forever, or 1 to 65535 [default: forever]
      --budget <SIZE>              The size to aim for (3MB, 2.5MiB, 800k), or none [default: the target's]
      --hard-limit <SIZE>          Never write above this size [default: the budget, else the target's hard limit]
      --allow-trim                 Allow shortening the range when no setting fits the budget
      --engine <ENGINE>            GIF engine: the target's (auto), the built-in one or gifski [default: auto] [possible values: auto, builtin, gifski]
      --strict-engine              Fail instead of falling back when the chosen engine is missing
      --no-optimise                Never run the gifsicle optimiser
      --shape <SHAPE>              Output shape [default: source] [possible values: source, 9:16, 4:5, 1:1]
      --framing <FRAMING>          How to reach another shape [default: smart] [possible values: smart, center, blur]
      --no-sample                  With --dry-run, skip the sample encodes (the size estimate is shown as pending). Without it, a dry run encodes short samples of each input in a temporary folder
      --crop-path <FILE>           With smart framing, write the full crop path as JSON to FILE
      --fit <TARGET>               Make each output an MP4 with audio that fits TARGET's size cap and length limit (re-encodes; accurate cut)
      --fit-max-size <SIZE>        Lower the target's size cap for this run: 50MB, 8MiB, 1GB, or bytes
      --fit-max-length <DURATION>  Lower the target's length limit (same syntax as -d)
      --fit-allow-trim             Shorten a range that is too long, or that cannot fit the cap even at the target's smallest size, instead of refusing it
      --start-timecode <TC|none>   Count timecode from this label instead of the video's own start timecode, or from 00:00:00:00 with "none". Quote drop-frame timecode in a shell: '01:00:00;00'
  -o, --output-dir <DIR>           Output folder (default: a "clips" folder next to each source; "upscaled" for upscale)
      --name <TEMPLATE>            Output name template: {source} {index} {index:03} {name} {name-or-range} {name-or-start} {start} {end} {range} {ext}
      --container <EXT>            Output container/extension (default: same as the source)
      --on-exists <ON_EXISTS>      What to do when an output file already exists [default: skip] [possible values: skip, overwrite, rename]
      --no-audio                   Drop all audio
      --audio <TRACKS>             Keep only these audio tracks (1-based), e.g. 1,2
      --no-subs                    Drop subtitles
  -j, --jobs <N>                   How many clips to process at once (default: half the CPU cores, max 4)
      --dry-run                    Show what would be done without writing anything
      --json                       Machine-readable output on stdout (NDJSON events, or one document for --dry-run)
  -h, --help                       Print help
```

### Clip and Upscale in One Pass

`--upscale` makes every clip phone-ready while it is cut: one ffmpeg process per clip, no
intermediate file. It accepts the upscale flags of [`rmedia upscale`](#upscale-options) (`--preset`,
`--reframe`, `--tier`, `--hdr`, `--motion`, `--crf`); `--crop-path` and `--no-analyze` are
`upscale`-only. Those flags without `--upscale` are a usage error (exit 2:
`error: --preset needs --upscale`). `--mode` does not apply (upscaling always
re-encodes) and outputs are always `.mp4`.

- Names: `{source}_{index:03}_{name-or-range}_{preset}.mp4` in `clips/` next to the source. With
  `-o` and several sources: `{source}/{source}_{index:03}_{name-or-range}_{preset}.mp4`.
- A clip from 0 to the end of the video is a whole-video upscale: `{source}_{preset}.mp4` in
  `upscaled/`.
- Folder scans skip `clips/`, `upscaled/` and `gifs/` (or the `-o` folder).

```bash
rmedia clip land.mp4 -s 0 -e 4 --upscale --preset reddit-feed-45
# ✓ …/clips/land_001_00-00-00.000_00-00-04.000_reddit-feed-45.mp4   (1080x1350, H.264)
```

### Clip and GIF in One Pass

`--gif` makes each clip a GIF (or `--format mp4` loop) with all `rmedia gif` options, written to
`gifs/` next to the source, with no intermediate video. Clips are named
`{source}_{index:03}_{name-or-range}_{target}.{ext}`. GIF flags without `--gif` are a usage
error (exit 2, `--target needs --gif`). `--crop-path` is refused for `clip` (exit 2; use
`rmedia gif` or `rmedia upscale`). With `--upscale` too, the upscale is skipped (a note:
`upscale skipped: a GIF is never larger than its source`). A `clip --gif --dry-run` samples like
`rmedia gif` (`--no-sample` skips it).

### Argument Rules (from clap)

| Rule | Detail |
|---|---|
| Inputs | At least one `INPUT`, unless `--inputs-from` is given |
| Clip source | `-s` is required unless `-l` or `--chapters` is given. `-l` and `--chapters` each conflict with `-s`, `-e` and `-d`, and with each other. `--chapters-select` and `--chapters-title` imply `--chapters` |
| `--list-kind`, `--edl-source` | Need `-l`. `--edl-source` also needs an EDL: `--list-kind edl`, or a list that `auto` reads as one |
| `--chapters-select` | 1-based chapter numbers and ranges, like `2,4-6`; `0` or a malformed range is exit 2 |
| End | `-e` conflicts with `-d`. With neither, the clip runs to the end of the video. |
| `-d` | A leading `+` is optional (`15` and `+15` are the same) |
| `-s`, `-e`, `-d` | Accept values starting with `-` so the time parser, not clap, reports negatives |
| `--no-audio` | Conflicts with `--audio` |
| `--audio` | Comma-separated, 1-based audio track numbers in source order |
| `-j` | Integer 1–64 |
| `--max-depth` | Integer ≥ 1 |

### Input Expansion

Implemented in `commands/scan.rs` › `expand_inputs`:

- Each `INPUT` is made absolute. Lines from `--inputs-from FILE` resolve against the list file's
  folder; lines from `--inputs-from -` resolve against the working directory. See
  [File Formats › Path lists](file-formats.md#path-lists---inputs-from).
- Folders are scanned with the scan flags (`--no-recursive`, `--max-depth`, `--include`,
  `--exclude`, `--hidden`, `--follow-symlinks`).
- rmedia's own outputs are excluded from folder scans so re-runs never clip earlier clips:
  - With `-o DIR`, that folder is excluded by real path. If `-o` is one of the scanned folders,
    the command fails with exit 3.
  - Every folder named `clips`, `upscaled` or `gifs` (rmedia's default output folders,
    case-insensitive; `gifs` from 0.4.0, issue #37) is skipped, with or without `-o`, and a note
    is printed: `note: skipped N folder(s) named "clips" or "upscaled" or "gifs" …`. Pass such a
    folder directly to use its videos.
- A video reached twice (as a file and through a folder, for example) is clipped once.
- If no inputs remain: `error: no input videos (folders contained no videos)`, exit 3.

### Option Defaults

| Option | Default |
|---|---|
| `--mode` | `fast` |
| `--no-smart-fallback` | off: smart jobs that cannot be smart-cut run in accurate mode |
| `--fit` | off. With it, `--container` defaults to `mp4` and `--mode` to accurate |
| `-o` | `<source folder>/clips` |
| `--name` | `{source}_{index:03}_{name-or-range}.{ext}`. With more than one source **and** `-o`: `{source}/{source}_{index:03}_{name-or-range}.{ext}` (one sub-folder per source). |
| `--container` | Source extension. In accurate mode, containers without an encode profile fall back to `mp4` with a warning. |
| `--on-exists` | `skip` |
| Streams | All video, audio and subtitle streams the output container supports |
| `-j` | clamp(CPU cores / 2, 1, 4) |

### Examples

```bash
rmedia clip game.mkv -s 1:30 -e 2:00
rmedia clip game.mkv -s 90 -d 15 --mode accurate -o clips/
rmedia clip game.mkv -l highlights.txt --dry-run
rmedia clip ~/Videos/matches -l intro.txt
rmedia scan ~/Videos --include '*.mp4' --paths | rmedia clip --inputs-from - -s 0 -d 10
```

Dry run (real output, paths shortened):

```text
$ rmedia clip v/a.mp4 -s 10.5 -e 15.5 --dry-run
#1   would write: /work/v/clips/a_001_00-00-10.500_00-00-15.500.mp4
     from /work/v/a.mp4  00:00:10.500 → 00:00:15.500  [fast]
     fast mode starts at the keyframe at 00:00:10.000 (00:00:00.500 early)
1 clip(s) planned, 0 would be skipped. Nothing was written (dry run).
```

Re-running when the output exists (default `--on-exists skip`):

```text
- /work/v/clips/a_001_00-00-10.500_00-00-15.500.mp4 skipped: output already exists
0 succeeded, 1 skipped, 0 failed, 0 cancelled
```

A completed run prints one line per job: `✓ <output>`, with `(actual S → E, requested S → E)`
when the produced span differs by more than 50 ms; `- <output> skipped: <reason>`;
`✗ <output> failed: <message>`; or `✗ <output> cancelled`. A totals line follows.

### Smart Mode

Added in 0.4.0 (feature 004). `--mode smart` gives the same frames as `accurate` but re-encodes
only the partial GOPs at each end of the range and stream-copies every whole GOP in between, so a
long clip is fast to make and keeps the source's picture quality. The three parts are joined and
the seams checked before the output is committed.

- It handles H.264 (Baseline, Main or High, 8-bit 4:2:0, progressive, constant frame rate) in
  mp4, mov, mkv or ts. Any other source is cut in accurate mode with the warning `smart cut not
  possible: <reason>; cutting in accurate mode` (`SMART_FALLBACK`); the job still succeeds.
  [Troubleshooting](../user/troubleshooting.md#smart-cut-not-possible-reason-cutting-in-accurate-mode)
  lists the 12 reasons and what to do about each.
- `--no-smart-fallback` makes the fallback an error. A reason found while planning is exit 3
  (`SMART_UNAVAILABLE`, nothing runs); a seam-check or parameter failure while running fails the
  job (exit 1).
- With `--upscale` or `--gif` the clip is re-encoded anyway, so it runs as accurate and prints
  the note `smart cut does not apply: the clip is re-encoded for upscaling/GIF`
  (`SMART_NOT_APPLIED`).
- An end at or past the video's last frame (or no end) copies the last GOPs to the end of the
  video: there is no tail to re-encode. `-s 24.10 -e 30` on a 30 s video gives `head 1.900 s
  (47 fr) re-encoded · copy 4.000 s (100 fr) · 68% copied`.
- While it runs, a smart job holds its parts and the joined file in the output folder, about
  twice the clip's size (estimated from the source's bytes per second). The plan warns
  (`DISK_FULL`) when the folder looks too small.
- Only the video is smart-cut. Audio is re-encoded once for the whole range with accurate
  mode's settings, and the other streams (audio tracks, subtitles, attachments) are the same as
  in accurate mode; text subtitles are cut by time.

Real output (paths shortened; `src.mp4` is 30 s at 25 fps with a keyframe every 2 s):

```text
$ rmedia clip src.mp4 --start 3.32 --end 20.72 --mode smart --dry-run
#1   would write: /work/clips/src_001_00-00-03.320_00-00-20.720.mp4
     from /work/src.mp4  00:00:03.320 → 00:00:20.720  [smart]
     smart: head 0.680 s (17 fr) re-encoded · copy 16.000 s (400 fr) · tail 0.720 s (18 fr) re-encoded · 92% copied
1 clip(s) planned, 0 would be skipped. Nothing was written (dry run).

$ rmedia clip src.mp4 --start 3.32 --end 20.72 --mode smart
✓ /work/clips/src_001_00-00-03.320_00-00-20.720.mp4  (smart, 92% copied)
1 succeeded, 0 skipped, 0 failed, 0 cancelled

$ rmedia clip open.mp4 --start 1.32 --end 6.72 --mode smart --dry-run
#1   would write: /work/clips/open_001_00-00-01.320_00-00-06.720.mp4
     from /work/open.mp4  00:00:01.320 → 00:00:06.720  [accurate]
     smart → accurate: the video has open GOPs (frames that depend on the previous GOP)
1 clip(s) planned, 0 would be skipped. Nothing was written (dry run).

$ rmedia clip open.mp4 --start 1.32 --end 6.72 --mode smart
warning: open_001_00-00-01.320_00-00-06.720.mp4: smart cut not possible: the video has open GOPs (frames that depend on the previous GOP); cutting in accurate mode
✓ /work/clips/open_001_00-00-01.320_00-00-06.720.mp4  (accurate (smart fallback: open_gop))
1 succeeded, 0 skipped, 0 failed, 0 cancelled

$ rmedia clip open.mp4 --start 1.32 --end 6.72 --mode smart --no-smart-fallback
error: command line: smart cut not possible: the video has open GOPs (frames that depend on the previous GOP)
$ echo $?
3
```

A batch dry run with smart jobs ends with a totals line such as
`smart: 3 jobs; fallback: 2 (open_gop 1, vfr 1)`. `--dry-run --json` shows each job's parts and
its five commands ([JSON Output › Smart cut](json-output.md#smart-cut)).

### Fit a Reddit Video (`--fit`)

Added in 0.5.0 (feature 005). `--fit TARGET` makes each output an MP4 with audio that is never
larger than the target's size cap and never longer than its length limit. The built-in target
is `reddit-video` (Reddit's limits: 1 GiB, 15:00, 1920 px, up to 60 fps; verified by a real
upload on 2026-11-23). Reddit doesn't allow video posts in 18+ (NSFW, adult) or private
communities, so a `reddit-video` output is for other communities and profiles. User targets live
in the `video-targets` folder ([File Formats › Video target files](file-formats.md#video-target-files-video-targetsjson)).

| Flag | Meaning |
|---|---|
| `--fit <TARGET>` | Fit each output to TARGET. Re-encodes with H.264 and AAC; the cut is accurate |
| `--fit-max-size <SIZE>` | Lower the size cap for this run: `50MB`, `8MiB`, `1GB` or bytes (decimal `MB`, binary `MiB`) |
| `--fit-max-length <DURATION>` | Lower the length limit (the `-d` syntax) |
| `--fit-allow-trim` | Keep the start of a range that is too long, or too long for the cap at the smallest size, instead of refusing it |
| `--list-fit-targets` | (`clip` only) List the targets and exit; with `--json`, as JSON |

The same flags work on `clip`, `upscale` (and `clip --upscale`) and `batch`. With a preset, the
preset sets the shape, size and reframing and the target sets the caps.

How the size is chosen (research R1–R4):

- When the budget covers the target's quality ceiling (`max_bpp`, 0.12 bits per pixel: about
  7.5 Mbit/s at 1080p30), the clip is encoded once at CRF 20 with that ceiling (`quality`), so a
  short clip is not padded to fill a large cap.
- Otherwise the video bitrate comes from the budget (the cap less a 2% container margin and the
  audio) and the clip is encoded in two passes (`budget`). If that bitrate is under the target's
  minimum (`min_bpp`, 0.03), the long side is scaled by 0.75 per step (1920 → 1440 → 1080 …)
  until it fits, but the short side never goes below the floor (480 px). At the floor, the audio
  is lowered toward its floor (64 kb/s). If that is still not enough, the range is refused
  (`BUDGET_UNREACHABLE`, with the smallest cap that would work) or, with `--fit-allow-trim`,
  trimmed to the longest start that fits.
- The length limit counts whole output frames: a range is cut so its last frame ends within the
  limit (at 29.97 fps a 10 s limit keeps 299 frames, 9.977 s), less than a frame shorter than
  asked when it is at the limit.
- Every output is measured before it is committed. One that is over the cap is encoded again
  with a lower bitrate, up to 3 times (never below 90% of the target's least bitrate); after that the job fails (`FIT_FAILED`, exit 1) and
  nothing is written.
- The size is never enlarged and the frame rate never raised. HDR sources are tone-mapped to SDR.
- Every fit encode runs on one encoder thread, so the same input always gives the same bytes.

Rules:

- The `--fit-*` flags need `--fit`; `--fit` with `--gif` is refused; a size or length above the
  target's own is refused (an override can only lower a limit). All exit 2.
- `--container` other than `mp4` is refused (exit 3). Without it, the output is `.mp4`.
- `--mode smart` prints `smart cut does not apply: the clip is re-encoded to fit its target`
  (`SMART_NOT_APPLIED`); `fast` is ignored silently. The cut is accurate either way.
- A name template can use `{target}`.

```text
$ rmedia clip --list-fit-targets
reddit-video   Reddit video post    1.07 GB · 15:00 · 1920 px · verified   built-in
sub-50mb       r/example rule       50.0 MB · 05:00 · 1920 px · unverified   user (/home/me/.config/rmedia/video-targets/sub-50mb.json)

$ rmedia clip talk.mp4 --start 0 --end 25 --fit reddit-video --dry-run
#1   would write: /work/clips/talk_001_00-00-00.000_00-00-25.000.mp4
     from /work/talk.mp4  00:00:00.000 → 00:00:25.000  [accurate]
     fit reddit-video: 1920x1080 30 fps quality · crf 20 ≤ 7,465 kb/s + 128 kb/s · ≤ 25.6 MB of 1.07 GB (a 25 s range)

$ rmedia clip talk.mp4 --start 0 --end 25 --fit reddit-video --fit-max-size 5MB
warning: talk_001_00-00-00.000_00-00-25.000.mp4: size lowered 1920x1080 → 1440x810 to fit reddit-video
✓ /work/clips/talk_001_00-00-00.000_00-00-25.000.mp4  4.9 MB of 5.0 MB (98%) · 1440x810 · 2 passes

$ rmedia clip talk.mp4 --start 0 --end 25 --fit reddit-video --fit-max-length 10
error: command line: the range (0:25) is longer than reddit-video allows (0:10); use --fit-allow-trim to keep the first 0:10

$ rmedia clip talk.mp4 --start 0 --end 25 --fit reddit-video --fit-max-size 200kB
error: command line: 25 s cannot fit 200 kB even at 854x480 (needs at least 1.4 MB); raise --fit-max-size or use --fit-allow-trim
```

Sizes print in decimal units, so the built-in 1 GiB cap shows as 1.07 GB. A lowered setting
or a trim is a `warning:` line; the clip still succeeds. A trimmed clip keeps the name of the
range you asked for. `--json` gives the plan's `fit` block and each outcome's `fit` block
([JSON Output › Fit](json-output.md#fit)).

### Cut by Chapters or a Cut List

Added in 0.6.0 (feature 006). Each source becomes the same clips a clip list gives, so `--mode`,
`--upscale`, `--gif`, `--fit`, `-o`, `--name` and `--on-exists` work unchanged.

```text
rmedia clip INPUT... --chapters [--chapters-select 2,4-6] [--chapters-title TITLE ...]
rmedia clip INPUT... --list FILE [--list-kind KIND] [--edl-source NAME]
rmedia clip INPUT... -s TIME [-e TIME | -d TIME] [--start-timecode TC|none]
```

| Flag | Values | Default | Notes |
|---|---|---|---|
| `--chapters` | flag | off | One clip per embedded chapter, named after its title. `{index}` is the chapter number, so a selection keeps the numbers (`_002_`, `_004_`). An input without chapters is skipped with a `NO_CHAPTERS` warning; when no input has any, nothing is cut (exit 5) |
| `--chapters-select SEL` | `2,4-6` | all | 1-based, in file order |
| `--chapters-title TITLE` | an exact title, any case; repeatable | none | Together with `--chapters-select`, a chapter matching either is cut. A selection that matches none of a video's chapters is exit 3 |
| `--list-kind KIND` | `auto`, `clips`, `youtube`, `edl`, `losslesscut`, `losslesscut-frames` | `auto` | `auto` reads an `.edl` file, or one starting with `TITLE:`, `FCM:` or an event line, as an EDL; a file starting with LosslessCut's `Start,End,Name` header as `losslesscut`; anything else as a clip list. It never guesses `youtube` or `losslesscut-frames` |
| `--edl-source NAME` | a clip, file or reel name in the EDL | see notes | Which of the EDL's sources to cut. Each video event's source is its `FROM CLIP NAME`, else its `FROM FILE`/`SOURCE FILE` name, else its reel. Without the flag: when the EDL names one source, every event applies to the input (with several inputs, only to the input whose file name matches); when it names several, only the events matching the input's file name are cut, and the rest are skipped with `EDL_OTHER_SOURCE` |
| `--start-timecode TC\|none` | timecode, or `none` | the video's own start timecode | Timecode positions count from this label; `none` counts from `00:00:00:00`. Also on `upscale` and `gif` |

Formats: [File Formats › Cut Lists](file-formats.md#cut-lists). With several inputs, a list
applies to every input, as a clip list does; an EDL's events go only to the input they name, and
a run where none matches is refused (exit 3) with an `--edl-source` hint.

Real dry runs (paths shortened). Chapters:

```text
$ rmedia clip talk.mkv --chapters-select 2,4 --dry-run
#1   would write: /work/clips/talk_002_Setup.mkv
     from /work/talk.mkv  00:00:02.000 → 00:00:04.000  [fast]  chapter 2 "Setup"
     fast mode starts at the keyframe at 00:00:00.000 (00:00:02.000 early)
#2   would write: /work/clips/talk_004_Outro.mkv
     from /work/talk.mkv  00:00:07.000 → 00:00:10.000  [fast]  chapter 4 "Outro"
     fast mode starts at the keyframe at 00:00:00.000 (00:00:07.000 early)
plan: 2 clips from talk.mkv (chapters)
2 clip(s) planned, 0 would be skipped. Nothing was written (dry run).
```

An EDL, with the time as written and its frame number under each clip:

```text
$ rmedia clip plain.mp4 --list cuts.edl --mode accurate --dry-run
#1   would write: /work/clips/plain_001_plain.mp4
     from /work/plain.mp4  00:00:04.200 → 00:00:04.560  [accurate]  /work/cuts.edl:3 event 001
     as written: 00:00:04:05 (frame 105) → 00:00:04:14 (frame 114)
#2   would write: /work/clips/plain_002_plain.mp4
     from /work/plain.mp4  00:00:08.320 → 00:00:08.720  [accurate]  /work/cuts.edl:6 event 002  dissolve 10
     as written: 00:00:08:08 (frame 208) → 00:00:08:18 (frame 218)
plan: 2 clips from plain.mp4 (cuts.edl, FCM NON-DROP FRAME)
skipped: /work/cuts.edl:5 event 002: EDL_TRANSITION_OUTGOING (the outgoing side of a dissolve or wipe has no length)
skipped: /work/cuts.edl:9 event 003: EDL_AUDIO_ONLY (audio only)
2 clip(s) planned, 0 would be skipped. Nothing was written (dry run).
```

A `dissolve` or `wipe` clip is the incoming side, cut without the effect. Skip codes and the JSON
form: [JSON Output › Cut Lists](json-output.md#cut-lists).

### Cancellation

`clip`, `upscale`, `gif` and `batch` catch Ctrl-C from the moment they start. The first Ctrl-C
prints `cancelling… (press Ctrl-C again to quit immediately)`, cancels the run, and still prints
the summary (exit 130). Pressed before the run starts (while the engine is located, folders are
scanned, the GPU is checked or the jobs are planned), nothing is written; with `--json` (not a
dry run) the output still ends with a `summary` line, without jobs. A second Ctrl-C makes a best-effort deletion of the temp
files and exits 130 at once. Children die with their process group / PDEATHSIG (Linux) or Job
Object (Windows). Anything left behind is purged by the next run's journal check
(`commands/clip.rs` › `execute`).

## `rmedia batch`

Runs a JSON or CSV manifest. The format is chosen by the file extension (`.json` or `.csv`; any
other extension is exit 3). See [File Formats › Manifests](file-formats.md#json-manifest-v1).

```text
$ rmedia batch --help
Run a batch manifest (.json or .csv) listing many videos and their clips

Usage: rmedia batch [OPTIONS] <MANIFEST>

Arguments:
  <MANIFEST>  Manifest file: .json (structured) or .csv (one row per clip)

Options:
      --continue-on-missing        Skip videos that do not exist instead of stopping before anything runs
      --ffmpeg <PATH>              Path to the ffmpeg executable (default: $RMEDIA_FFMPEG, then bundled, then PATH)
      --ffprobe <PATH>             Path to the ffprobe executable (default: $RMEDIA_FFPROBE, then bundled, then PATH)
      --mode <MODE>                Default mode for clips the manifest does not specify [possible values: fast, accurate, smart]
      --gifsicle <PATH>            Path to gifsicle, the optional GIF optimiser (default: the gifsicle_path setting, $RMEDIA_GIFSICLE, then bundled, then PATH)
      --no-smart-fallback          With smart mode: fail a job that cannot be smart-cut instead of cutting it in accurate mode (unless the manifest says otherwise)
      --gifski <PATH>              Path to gifski, the optional best-quality GIF engine (default: the gifski_path setting, $RMEDIA_GIFSKI, then bundled, then PATH)
  -o, --output-dir <DIR>           Default output folder for clips the manifest does not specify
      --name <TEMPLATE>            Default name template
  -v, --verbose...                 More detail (show ffmpeg commands with -v)
      --container <EXT>            Default output container/extension
  -q, --quiet                      Only print errors and the final summary
      --on-exists <ON_EXISTS>      What to do when an output file already exists (default: skip) [possible values: skip, overwrite, rename]
  -j, --jobs <N>                   How many clips to process at once
      --upscale                    Upscale every video the manifest does not turn upscaling off for (feature 002)
      --preset <ID>                Device preset (see `upscale --list-presets`) [default: phone-fill]
      --reframe <REFRAME>          How to fill a screen of a different shape: follow the subject, crop the centre, or show the whole frame over a blurred background [default: smart] [possible values: smart, center, blur]
      --tier <TIER>                Quality tier: chosen for this machine (auto) or forced [default: auto] [possible values: auto, cpu, gpu, ai]
      --hdr <HDR>                  HDR sources: convert to standard range (sdr) or keep HDR (HDR-capable presets only) [default: sdr] [possible values: sdr, keep]
      --motion <MOTION>            Smart-reframe camera speed [default: normal] [possible values: calm, normal, fast]
      --crf <N>                    Override the preset's quality (CRF, lower = better and bigger)
      --gif                        Make a GIF of every clip the manifest does not turn GIF export off for (feature 003)
      --target <ID>                GIF target (see `gif --list-targets`) [default: reddit-post]
      --format <FORMAT>            Output format [default: gif] [possible values: gif, mp4]
      --width <N>                  Output width in pixels; never above the source's [default: the target's]
      --fps <N>                    Frames per second, at most 50 for a GIF [default: the target's]
      --colors <N>                 Palette size, 2 to 256 (built-in engine) [default: the target's]
      --dither <MODE>              Dithering: none, bayer, bayer:0..5, floyd-steinberg or sierra [default: the target's]
      --lossy <N>                  gifsicle lossy compression, 0 to 200 (needs gifsicle) [default: the target's]
      --loop <N>                   How many times it plays: forever, or 1 to 65535 [default: forever]
      --budget <SIZE>              The size to aim for (3MB, 2.5MiB, 800k), or none [default: the target's]
      --hard-limit <SIZE>          Never write above this size [default: the budget, else the target's hard limit]
      --allow-trim                 Allow shortening the range when no setting fits the budget
      --engine <ENGINE>            GIF engine: the target's (auto), the built-in one or gifski [default: auto] [possible values: auto, builtin, gifski]
      --strict-engine              Fail instead of falling back when the chosen engine is missing
      --no-optimise                Never run the gifsicle optimiser
      --shape <SHAPE>              Output shape [default: source] [possible values: source, 9:16, 4:5, 1:1]
      --framing <FRAMING>          How to reach another shape [default: smart] [possible values: smart, center, blur]
      --no-sample                  With --dry-run, skip the sample encodes (the size estimate is shown as pending). Without it, a dry run encodes short samples of each input in a temporary folder
      --crop-path <FILE>           With smart framing, write the full crop path as JSON to FILE
      --fit <TARGET>               Make each output an MP4 with audio that fits TARGET's size cap and length limit (re-encodes; accurate cut)
      --fit-max-size <SIZE>        Lower the target's size cap for this run: 50MB, 8MiB, 1GB, or bytes
      --fit-max-length <DURATION>  Lower the target's length limit (same syntax as -d)
      --fit-allow-trim             Shorten a range that is too long, or that cannot fit the cap even at the target's smallest size, instead of refusing it
      --dry-run                    Show what would be done without writing anything
      --json                       Machine-readable output on stdout
  -h, --help                       Print help
```

Notes:

- Only flags actually given act as defaults, and the manifest's own values win. The layering is
  built-in < CLI flags < manifest `defaults` < per video < per clip. See
  [File Formats › Option layering](file-formats.md#option-layering).
- A video can take its clips from its chapters or a cut list instead of `clips` (0.6.0):
  `chapters`, `cut_list`, `list_kind`, `edl_source` and `start_timecode` in the manifest. See
  [File Formats › Cut lists in manifests](file-formats.md#cut-lists-in-manifests). `batch` has
  no `--chapters` or `--list` of its own.
- `batch` has **no** stream-selection flags (`--no-audio`, `--audio`, `--no-subs`). Use the
  manifest's `audio` / `subtitles` options (JSON only).
- With more than one source, `-o` given, and no `--name`, the default template switches to one
  sub-folder per source, as in `clip`.
- `--continue-on-missing`: sources whose files do not exist are dropped with a stderr warning:
  `warning: <origin>: <path> not found; skipping its N clip(s)`. If none remain, exit 3. Without
  this flag, a missing source is a `SOURCE_MISSING` plan error and nothing runs (exit 3).
- `-j` is 1–64. The default is the same as `clip`.
- **Upscaling** (feature 002) follows the manifest's `upscale` options
  ([File Formats › Upscaling](file-formats.md#upscaling-in-manifests)). The upscale flags
  `--preset`, `--reframe`, `--tier`, `--hdr`, `--motion` and `--crf` fill the fields of the videos
  that the manifest upscales, under the manifest's own values; on their own they never turn
  upscaling on. `--upscale` turns it on for every video (a manifest `"enabled": false` still wins).
  The GPU check runs only when some job is upscaled on a tier other than a forced `cpu`.

```bash
rmedia batch jobs.json
rmedia batch phone.json --preset reddit-916      # fills videos with "upscale": {}
rmedia batch jobs.csv --upscale --tier cpu       # every row upscaled on the CPU
rmedia batch jobs.csv --dry-run --json
rmedia batch jobs.csv --json > run.ndjson
```

`batch --gif` makes a GIF of every clip the manifest does not turn GIF export off for; GIF flags
without `--gif` only fill the manifest's own `gif` layers (a warning when it has none). A batch
dry run never samples (the estimates are `pending`), so `--no-sample` and `--crop-path` are usage
errors for `batch` (exit 2).

## `rmedia scan`

Lists real videos in folders. Files can also be given as roots, and file roots bypass the
extension and glob filters.

```text
$ rmedia scan --help
Find the videos in folders (recursively) and list them

Usage: rmedia scan [OPTIONS] <PATH>...

Arguments:
  <PATH>...  Folders (or files) to scan

Options:
      --ffmpeg <PATH>    Path to the ffmpeg executable (default: $RMEDIA_FFMPEG, then bundled, then PATH)
      --no-recursive     Only look at the top level of each folder
      --ffprobe <PATH>   Path to the ffprobe executable (default: $RMEDIA_FFPROBE, then bundled, then PATH)
      --max-depth <N>    Maximum folder depth (1 = top level only)
      --gifsicle <PATH>  Path to gifsicle, the optional GIF optimiser (default: the gifsicle_path setting, $RMEDIA_GIFSICLE, then bundled, then PATH)
      --include <GLOB>   Only include matching paths (glob, relative to the folder; repeatable), e.g. "*.mp4"
      --exclude <GLOB>   Exclude matching paths (glob; repeatable), e.g. "**/drafts/**"
      --gifski <PATH>    Path to gifski, the optional best-quality GIF engine (default: the gifski_path setting, $RMEDIA_GIFSKI, then bundled, then PATH)
      --hidden           Include hidden files and folders
  -v, --verbose...       More detail (show ffmpeg commands with -v)
      --follow-symlinks  Follow symbolic links (loops are detected)
  -q, --quiet            Only print errors and the final summary
      --paths            Print only the paths of found videos, one per line (pipe into `clip --inputs-from -`)
      --json             Print the result as one JSON document
  -h, --help             Print help
```

| Flag | Notes |
|---|---|
| `--include`, `--exclude` | Globs matched against the path relative to the root, case-insensitive on every OS. `**` spans folders. An invalid glob is exit 3. |
| `--paths` | Conflicts with `--json`. Implies quiet. Skips (with a stderr warning) names containing a line break or invalid UTF-8, so piping into `--inputs-from -` cannot inject extra entries. |
| `--hidden` | Also enters dot-folders and Windows Hidden/System entries |
| `--follow-symlinks` | Loops are reported as `inaccessible` rejections |

A root that does not exist fails with exit 3 before the engine is located. Ctrl-C cancels the
scan (exit 130).

Human output (real run, paths shortened). Each video is one stdout row: duration, resolution,
fps, codec, size, path. The totals line goes to stderr:

```text
$ rmedia scan v
00:00:30.000    640x360   25.00  h264       3.1 MB  /work/v/a.mp4
00:00:20.000    320x240   25.00  h264     718.1 KB  /work/v/sub/b.mkv
2 video(s), 1 rejected (-v lists them); skipped 0 hidden, 0 temp, 0 symlink, 0 excluded, 0 online-only (0.1 s)
```

## `rmedia upscale`

Makes each input video phone-ready: it scales and reframes the whole video to a device preset's
screen size, re-encodes it and verifies the result. Added in the unreleased 0.2.0
([release notes](../releases/0.2.0.md)). The CPU, GPU and AI tiers, smart reframe, manifest
upscaling (`batch`) and `clip --upscale` exist ([Roadmap](../roadmap.md)).

```text
rmedia upscale [OPTIONS] [INPUT]...
rmedia upscale --list-presets [--json]
```

Each input is processed whole, one job per video. Inputs are files, folders (scanned with the
`scan` options) or `--inputs-from FILE|-`. `INPUT` is required unless `--inputs-from` or
`--list-presets` is given. To upscale part of a video, use `rmedia clip … --upscale` (one pass,
no intermediate file) or a manifest.

### Upscale Options

| Flag | Values | Default | Notes |
|---|---|---|---|
| `--preset ID` | an id from `--list-presets` | `phone-fill` | An unknown id is an input error (exit 3, `PRESET_UNKNOWN`) |
| `--reframe` | `smart`, `center`, `blur` | `smart` | `smart` follows faces (needs the YuNet model, otherwise `blur` with a warning). `center` crops the middle; `blur` keeps the whole frame over a blurred background |
| `--tier` | `auto`, `cpu`, `gpu`, `ai` | `auto` | `auto` takes the GPU tier when `doctor` found a usable Vulkan GPU that is not slower than the CPU and has not failed since, otherwise `cpu`; it never takes `ai` (it suggests it under 720p). `ai` needs a GPU that passed the AI self-test (60 s of 480p predicted in 10 min or less) and SDR output. A forced tier the machine cannot run stops with `TIER_UNAVAILABLE` (exit 3) |
| `--hdr` | `sdr`, `keep` | `sdr` | `sdr` tone-maps HDR sources. `keep` needs an HDR-capable preset, otherwise `HDR_UNSUPPORTED` (exit 3) |
| `--motion` | `calm`, `normal`, `fast` | `normal` | Smart-reframe camera speed |
| `--crf N` | 0 to 51 | the preset's value | Lower is better quality and a bigger file |
| `--crop-path FILE` | path | none | Writes the per-frame crop path of the one smart-reframe video as `{"schema":1,"fps","crop":[w,h],"x":[…]}`. Analyses first (with or without `--dry-run`); exit 2 when the run has no or several smart videos, or with `--no-analyze`; exit 3 when FILE is one of the run's videos |
| `--no-analyze` | flag | off | With `--dry-run`, skips the smart-reframe analysis (shown as `pending`) |
| `--list-presets` | flag | off | Lists presets and exits |

Scan options (`--no-recursive`, `--max-depth`, `--include`, `--exclude`, `--hidden`,
`--follow-symlinks`) and the shared options `-o`, `--name`, `--container`, `--on-exists`,
`--no-audio`, `--audio`, `--no-subs`, `-j`, `--dry-run`, `--json`, `--ffmpeg`, `--ffprobe`, `-v`
and `-q` are accepted, with these differences from `clip`:

- There is no `--mode`: upscaling always re-encodes.
- `-s/-e/-d` take timecode and frame numbers (0.6.0), and `--start-timecode` is accepted;
  `--chapters` and `-l` are not (upscale cuts one range).
- Outputs are always `.mp4`. Another `--container` is ignored with the warning
  `upscaled outputs are always .mp4`.
- The default output folder is `upscaled/` next to each source (`-o` replaces it). While
  scanning folders, folders named `upscaled` or `clips` and the `-o` folder are excluded.
- The default name is `{source}_{preset}.mp4`. The name template also accepts `{preset}`, which
  is valid only for upscale jobs.

### Presets

`rmedia upscale --list-presets` (real output, no user presets):

```text
phone-fill       1080x2340  HEVC   Phone fill (default)
                 for: iPhone 15–18 (all sizes, incl. Air), Galaxy S22–S26, Pixel 8–11 (≈1% bars)
phone-fill-hd    1440x3120  HEVC   Phone fill HD
                 for: 1440p phones (Galaxy S Ultra, Pixel Pro XL), iPhone Pro Max
pixel-tall       1080x2400  HEVC   Pixel tall
                 for: Pixel 8–11 (incl. 10 Pro XL), Tall 20:9 Android phones
reddit-916       1080x1920  H.264  Reddit 9:16
                 for: Reddit full-screen player
reddit-feed-45   1080x1350  H.264  Reddit feed 4:5
                 for: Reddit feed
fold-inner       1080x1200  HEVC   Fold inner
                 for: Galaxy Z Fold inner screen, Pixel Fold / Pixel 9–10 Pro Fold inner screen
duo              1080x1566  HEVC   iPhone Duo
                 for: iPhone Duo (foldable)
```

User presets are `*.json` files in a `presets` folder inside the config directory
([Configuration](../administration/configuration.md#file-locations)). They follow
`specs/002-mobile-upscale/contracts/preset.schema.json`. A file that is invalid is skipped; the
text listing prints `warning: preset file … ignored: …` and `--json` lists it under `problems`.
User presets are tagged `[user]` in the text listing. The JSON form is documented in
[JSON Output](json-output.md#rmedia-upscale---list-presets---json).

### Planning and Running

- The plan shows the preset, reframe, tier and the reason for the tier choice, an estimated size
  and time, and any warnings. Example (real dry run):

  ```text
  #1   would write: /work/upscaled/t_phone-fill.mp4
       from /work/t.mp4  00:00:00.000 → 00:00:02.000  [upscale]
       preset phone-fill 1080x2340, reframe smart, tier cpu (auto: the classical CPU tier)
       reframe: smart, 2 shot(s); blurred background 00:00–00:10
       estimate ~5.9 MB, ~7 s
  ```

- Presets with platform limits (for example the Reddit presets) produce a `LIMIT_EXCEEDED`
  warning when the predicted size or the duration exceeds the limit. For size, the video bitrate
  is capped to fit.
- With `--fit` (0.5.0), the target's size cap and length limit replace the preset's limits, and
  the size is guaranteed rather than estimated ([Fit a Reddit Video](#fit-a-reddit-video---fit)).
- rmedia warns when an output folder has less free space than the summed estimates plus 20%.
- A source already at or above the target size is flagged (`no_upscale_needed`).
- After encoding, rmedia probes the output; a bad output fails the job with `VERIFY_FAILED`.
- The engine must provide the preset's encoder (`libx265` for HEVC presets, `libx264` for H.264
  presets) and the filters upscaling uses; otherwise planning reports `ENGINE_MISSING` and the
  command exits 4. Check with [`rmedia doctor`](#rmedia-doctor).
- Ctrl-C cancels as for `clip`; no partial output is left.

Exit codes are those in [Exit Codes](#exit-codes).

## `rmedia gif`

Makes GIFs (or silent "Reddit MP4" loops) that fit a Reddit size budget. Added in
0.3.0 ([release notes](../releases/0.3.0.md)).

```text
rmedia gif [OPTIONS] [INPUT]...
rmedia gif --list-targets [--json]
```

One job per input, over the range `-s/-e/-d` (default: the whole video; timecode, frame
numbers and `--start-timecode` work as for `clip`). Inputs are files,
folders (scanned with the `scan` options) or `--inputs-from FILE|-`. Outputs go to `gifs/` next
to each source (`-o` replaces it). Default names: `{source}_{target}.{ext}` for the whole video,
and `{source}_{index:03}_{name-or-range}_{target}.{ext}` when `-s/-e/-d` select a part of it
(`{ext}` is `gif` or `mp4`).

### GIF Options

| Flag | Values | Default | Notes |
|---|---|---|---|
| `--target ID` | an id from `--list-targets` | `reddit-post` | Built in: `reddit-post` (8 MB aim, 100 MB limit, Reddit's post GIF limit confirmed by a real upload on 2026-11-23), `reddit-comment` (3 MB / 8 MB, **unverified** estimates; check Reddit's Help Center), `max-quality` (gifski when found), `flat-ui`. Unknown id: exit 3 (`TARGET_UNKNOWN`) |
| `--format` | `gif`, `mp4` | `gif` | `mp4` is a silent, fast-start H.264 loop at the source's rate, by default at most the target's `mp4.max_fps` (60 for `reddit-post` and `max-quality`, 30 for `reddit-comment` and `flat-ui`), usually 5× or more smaller |
| `--width N` | 64 to 1920 | the target's | Never above the source's (a GIF is never enlarged; a note says so) |
| `--fps N` | 1 to 50 (GIF), 1 to 60 (MP4) | the target's | GIF delays are whole centiseconds: 10, 20, 25 and 50 fps are exact, others average out (a `TIMING_APPROXIMATE` note) |
| `--colors N` | 2 to 256 | the target's | Built-in engine only |
| `--dither MODE` | `none`, `bayer`, `bayer:0..5`, `floyd-steinberg`, `sierra` | the target's | Built-in engine only |
| `--lossy N` | 0 to 200 | the target's | gifsicle's lossy level; without gifsicle it is ignored with `ENGINE_FALLBACK` |
| `--loop N` | `forever`, 1 to 65535 | `forever` | Plays, not repeats (`--loop 1` plays once) |
| `--budget SIZE` | `3MB`, `2.5MiB`, `800k`, `none` | the target's | The size to aim for; alone it is also the hard limit. `none` turns the search off |
| `--hard-limit SIZE` | size | the budget, else the target's | Never written above this |
| `--allow-trim` | flag | off | When nothing fits, keep the start of the range that does |
| `--engine` | `auto`, `builtin`, `gifski` | `auto` (the target's) | gifski is the best-quality engine (AGPL-3.0, bundled where the licence allows) |
| `--strict-engine` | flag | off | A missing engine is an error (exit 4, `ENGINE_MISSING`) instead of a fallback |
| `--no-optimise` | flag | off | Never run gifsicle |
| `--shape` | `source`, `9:16`, `4:5`, `1:1` | `source` | |
| `--framing` | `smart`, `center`, `blur` | `smart` | `smart` follows faces with 002's analysis (needs the YuNet model, otherwise `blur`) |
| `--no-sample` | flag | off | With `--dry-run`, skip the sample encodes (the estimate is `pending`) |
| `--crop-path FILE` | path | none | As for `upscale`: the one smart-framed video's crop path as JSON |
| `--gifsicle PATH`, `--gifski PATH` | path | lookup order | Override the engine lookup (below) |
| `--list-targets` | flag | off | Lists targets (built-in and `<config>/gif-targets/*.json`) and exits. User targets end in `[user]`, or `[user override]` when they replace a built-in id |

`--mode` does not exist for `gif` (GIF export always re-encodes). `--container` (use `--format`),
`--audio`, `--no-audio` and `--no-subs` are usage errors (exit 2): the output is always silent and
has no subtitles.

### Size Budget

With a budget, a bounded search (at most 9 encodes) samples three 1 s windows of the range and
lowers the least visible settings first: gifsicle lossy (free re-runs), dither, colours, frame
rate (down to 10 fps), then width (down to 320 px for `reddit-post`). For gifski it lowers
`lossy_quality`; for the MP4 the CRF (+3 three times) before the width. The full encode follows,
with one retry a step down when it misses the aim. The summary lists what was lowered:

```text
✓ …/gifs/busy10_reddit-post.gif  (2.7 MB, 378x212, 10.000 fps, 128 colours, dither bayer:5, builtin)
  budget search: 8 encodes; lowered lossy 10 → 70, dither bayer 4 → bayer 5, colours 256 → 128, fps 15.0 → 10.0, width 720 → 378
```

Over the aim but within the limit: kept, with `OVER_RECOMMENDED`. Over the limit even at the
lowest settings: the job fails with `BUDGET_UNREACHABLE` (exit 1), nothing is written, and the
error says how many seconds would fit (`--allow-trim` keeps that part).

A dry run samples each input and shows the predicted result (`estimate ~2.3 MB (after the budget
search); lowered …`) and, for `reddit-post`, once per run: `note: as a Reddit MP4 … this would be
about 398 kB`.

### GIF Engine Lookup Order

gifsicle and gifski are optional and found like ffmpeg: `--gifsicle`/`--gifski`, then the
`gifsicle_path`/`gifski_path` settings, then `$RMEDIA_GIFSICLE`/`$RMEDIA_GIFSKI`, then the bundled
`rmedia-gifsicle`/`rmedia-gifski` next to the executable, then `PATH` (never inside an input or
scratch folder). Each must identify itself (`--version`) as version 1.x. Without them everything
still works: the built-in engine replaces gifski (`ENGINE_FALLBACK`) and no post-pass runs.

## `rmedia doctor`

Reports the engine in use and its capabilities (FR-026).

```text
$ rmedia doctor --help
Show the video engine in use and its capabilities

Usage: rmedia doctor [OPTIONS]

Options:
      --ffmpeg <PATH>    Path to the ffmpeg executable (default: $RMEDIA_FFMPEG, then bundled, then PATH)
      --json             Print the report as JSON
      --ffprobe <PATH>   Path to the ffprobe executable (default: $RMEDIA_FFPROBE, then bundled, then PATH)
      --recheck          Run the GPU self-tests again now (normally they run only when the hardware, driver or app version changes)
      --gifsicle <PATH>  Path to gifsicle, the optional GIF optimiser (default: the gifsicle_path setting, $RMEDIA_GIFSICLE, then bundled, then PATH)
      --gifski <PATH>    Path to gifski, the optional best-quality GIF engine (default: the gifski_path setting, $RMEDIA_GIFSKI, then bundled, then PATH)
  -v, --verbose...       More detail (show ffmpeg commands with -v)
  -q, --quiet            Only print errors and the final summary
  -h, --help             Print help
```

Real output with the engine selected through `RMEDIA_FFMPEG` / `RMEDIA_FFPROBE` (hence `config`;
an installed package reports `bundled`):

```text
$ rmedia doctor
ffmpeg:   /work/binaries/rmedia-ffmpeg-x86_64-unknown-linux-gnu (config)
ffprobe:  /work/binaries/rmedia-ffprobe-x86_64-unknown-linux-gnu (config)
version:  n9.0.2-31-gc89d6ee1ca-20261021
encoder:  aac         yes
encoder:  libopus     yes
encoder:  libvpx-vp9  yes
encoder:  libx264     yes
encoder:  libx265     yes
filters:  all upscaling filters present
tier:     cpu  yes, 35 fps
tier:     gpu  yes, 21 fps
tier:     ai   no, 0.3 fps (too slow on Intel(R) Graphics (RPL-U) (integrated): about 106 min for 60 s of 480p (limit 10 min))
gpu:      0 Intel(R) Graphics (RPL-U) (integrated) — usable
gpu:      1 llvmpipe (LLVM 20.1.2, 256 bits) (software) — not used: software renderer
model:    face_detection_yunet_2026may.onnx ok
model:    realesr-animevideov3 (x2, x3, x4) ok
model:    rmedia-sr ok
checked:  2026-10-19T05:51:14Z
accurate mode can write: mp4, m4v, mov, mkv, ts, webm
status:   ready
```

The `filters:` line reports whether the filters that `rmedia upscale` uses are present
(`zscale`, `cas`, `hqdn3d`, `bwdif`, `gblur`, `tonemap`, `sendcmd`, `scdet`, `libplacebo`,
`libvmaf`). When some are missing it reads `filters:  missing <names> (upscaling needs some of
these)`. A missing filter does not change `status` or the exit code; `rmedia upscale` checks
the filters it needs when it plans. `--json` lists every filter under `filters`.

The `tier:`, `gpu:`, `model:` and `checked:` lines come from the machine capability check
(added in 0.2.0). It lists the Vulkan devices, rejects software renderers (llvmpipe,
lavapipe, SwiftShader), and times a short CPU and GPU self-test that includes the preset's
encoder (`fps`). The result is stored in `capability.json` in the state folder and reused until
the hardware, driver, engine or app version changes; the first check takes a few seconds, later
ones about 0.1 s. `--recheck` runs it again. `rmedia upscale` runs the same check. A tier that
failed after being chosen automatically is listed as `demoted:` and is not chosen again until
the next check. A missing GPU never changes `status` or the exit code.

From 0.4.0, a line after the GIF lines reports smart cut: `smart cut: available (libx264)`,
or `smart cut: unavailable — <reason>` when the engine has no `libx264`. It does not change
`status` or the exit code (smart jobs fall back to accurate mode). `--json` adds
`"smart": {"available": true, "reason": null}`.

From 0.3.0, four lines after `accurate mode can write:` report GIF export
(`crates/rmedia-cli/src/commands/doctor.rs` › `gif_lines`):

```text
gif:      yes (palettegen, paletteuse, gif muxer)
reddit mp4: yes (libx264)
gifsicle: 1.98 (bundled /path/to/rmedia-gifsicle)
gifski: 1.34.0 (bundled /path/to/rmedia-gifski)
```

`gif:` and `reddit mp4:` read `no (missing <names>)` when a filter, muxer or `libx264` is
absent. A missing optional engine reads `gifsicle: no (<reason>; set gifsicle_path or
RMEDIA_GIFSICLE)`. User GIF target files that cannot be used print `problem:  GIF target file
<file: message>`. None of these change `status` or the exit code. `--json` adds them as the `gif`
block ([JSON Output › doctor](json-output.md#doctor)).

From 0.5.0, a line reports the video targets for `--fit`: `video targets: 2 (reddit-video,
sub-50mb)`, or `fit: unavailable — <reason>` when `libx264` or `aac` is missing. A target file
that cannot be used prints `problem:  video target file <file> ignored: <message>`. Neither
changes `status` or the exit code. `--json` adds the `fit` block
([JSON Output › doctor](json-output.md#doctor)).

Problems print to stderr as `problem:  <text>`. The exit code is 0 when the engine was found and
its encoder list read; otherwise 4. "No encoders for accurate mode" is reported as a problem, but
the status stays `ready`, because fast mode still works.

## Exit Codes

From `crates/rmedia-cli/src/main.rs` › `exit`, `RunSummary.exit_code`, and clap. Verified by
running the binary (see [JSON Output](json-output.md)).

| Code | Meaning | Typical causes |
|---|---|---|
| `0` | Every job succeeded or was skipped (smart jobs that fell back to accurate mode included); a dry run that planned without errors; `scan`/`doctor` succeeded; `--help`/`--version` | — |
| `1` | At least one job failed, or a single job was cancelled while the run continued | `ENGINE_FAILED`, `VERIFY_FAILED`, `DISK_FULL`, `OUTPUT_UNWRITABLE`, `INTERNAL`; for GIF jobs, `BUDGET_UNREACHABLE` at run time; for a fit, `FIT_FAILED` (still over the cap after 3 retries); with `--no-smart-fallback`, a smart job whose seam check failed |
| `2` | Usage error (clap, or a flag combination the command refuses) | Unknown flag, `-e` together with `-d`, missing required argument; `--chapters*` with `--list` or `-s/-e/-d`, a bad `--chapters-select`; `--list-kind` or `--edl-source` without `--list`, `--edl-source` with a list that isn't an EDL; a GIF flag without `--gif` on `clip`, `--fps` above 50 for a GIF, `--hard-limit` with `--budget none`; a `--fit-*` flag without `--fit`, `--fit` with `--gif`, a fit override above the target's limit |
| `3` | Invalid input; nothing ran | Clip list / manifest errors, a malformed EDL (every bad line listed), an EDL with no events for the video (or, with several inputs, for any of them), a drop-frame EDL on a video without drop-frame, an EDL whose every event falls outside the video, a chapter selection matching none of a video's chapters, end not after start, missing source, unsupported container, invalid glob, scan root missing; for `upscale`: unknown preset, `--hdr keep` with a preset that cannot keep HDR, a forced `--tier gpu` or `ai`; for GIF export: unknown target (`TARGET_UNKNOWN`), a size limit under 64 KiB without `--allow-trim`; with `--no-smart-fallback`, a source that cannot be smart-cut (`SMART_UNAVAILABLE`); for a fit, an unknown target (`TARGET_UNKNOWN`), a range over the length limit (`RANGE_TOO_LONG`), a cap the range cannot fit even at the smallest size (`BUDGET_UNREACHABLE`), a container other than mp4 |
| `4` | Engine missing, too old, or a required encoder or filter absent | `ENGINE_MISSING` (plans whose only errors are engine errors also return 4); for `upscale` also a missing `libx265`/`libx264` or upscaling filter; for a fit, a missing `libx264` or `aac`; for GIF export, with `--strict-engine`, a missing gifski (or a missing gifsicle when a lossy level is set) |
| `5` | `--chapters` and no input had chapters; nothing was cut (0.6.0) | `NO_CHAPTERS`. With several inputs where some have chapters, the others are skipped with a `NO_CHAPTERS` warning and the exit code follows the run. On Windows, 5 is also `ERROR_ACCESS_DENIED`; scripts can rely on it anyway |
| `130` | Cancelled (Ctrl-C) | First Ctrl-C after the summary (also before the run starts), or immediately on the second |
