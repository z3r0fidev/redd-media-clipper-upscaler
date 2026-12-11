# Quickstart: Cut Lists From Timecode, Chapters and EDL

**Feature**: 006-cut-lists | **Date**: 2026-12-10

A run guide that proves the feature end to end, one section per success criterion. Formats and
flags: [contracts/](./contracts/). Types: [data-model.md](./data-model.md).

## Prerequisites

```bash
export RMEDIA_FFMPEG=$PWD/binaries/rmedia-ffmpeg-x86_64-unknown-linux-gnu
export RMEDIA_FFPROBE=$PWD/binaries/rmedia-ffprobe-x86_64-unknown-linux-gnu
cargo build -p rmedia-cli
alias rmedia=$PWD/target/debug/rmedia
cd "$(mktemp -d)"
```

Fixtures come from `rmedia-testkit` in the tests. To check by hand, make them with the bundled
ffmpeg (research R6 gives the chapter metadata file `m.txt`):

```bash
ff=$RMEDIA_FFMPEG
$ff -v error -f lavfi -i testsrc2=size=320x240:rate=25:duration=10 -f lavfi -i sine=duration=10 \
    -f ffmetadata -i m.txt -map 0:v -map 1:a -map_chapters 2 -c:v libx264 -c:a aac -shortest ch.mkv
$ff -v error -f lavfi -i testsrc2=size=320x240:rate=30000/1001:duration=120 -timecode '01:00:00;00' \
    -c:v libx264 tc2997.mp4
$ff -v error -f lavfi -i testsrc2=size=320x240:rate=25:duration=60 -c:v libx264 plain.mp4
```

## SC-003 and Story 1: one clip per chapter

```bash
rmedia clip ch.mkv --chapters --dry-run          # 5 clips, named after the titles, chapter 1–5
rmedia clip ch.mkv --chapters --dry-run --json | jq '.jobs[].origin'
time rmedia clip ch.mkv --chapters --dry-run     # under 5 s (SC-003 asks 20 chapters: tests use 20)
rmedia clip ch.mkv --chapters-select 2,4 -o out   # 2 clips, named _002_ and _004_
rmedia clip ch.mkv --chapters-title outro -o out  # 1 clip
rmedia clip plain.mp4 --chapters; echo $?        # NO_CHAPTERS, exit 5, nothing written
```

Expect: the output names are safe on Windows (`a_b_c__` style for `a/b:c*?`), unique, and each
clip's ffprobe duration matches its chapter within one frame.

## SC-001, SC-002 and Story 2: timecode and frame numbers

```bash
rmedia clip plain.mp4 -s 00:00:10:12 -e 00:00:20:00 --mode accurate -o out   # frames 262–499
rmedia clip plain.mp4 -s 262f -e 500f --mode accurate -o out2                 # same frames
rmedia clip tc2997.mp4 -s '01:01:00;02' -d 300f --mode accurate --dry-run     # frame 1800 from the start timecode
rmedia clip tc2997.mp4 -s '01:01:00;00' --dry-run; echo $?                     # refused: skipped label, exit 3
rmedia clip plain.mp4 -s '00:00:10;00' --dry-run; echo $?                      # refused: DF at 25 fps, exit 3
rmedia clip plain.mp4 -s 00:01:30.50 -e 00:01:31 --dry-run                     # still 90.5 s (Clarification 2)
```

Automated: `cargo test -p rmedia-core timecode` (SC-002's generated table: every minute boundary
over 24 h at 29.97 and 59.94), and the SC-001 frame matrix (`tests/cutlist_frames.rs`): every rate
in the spec, MKV and MP4, accurate and smart, checking the first and last frame numbers.

## Story 3: an EDL

```bash
cat > cuts.edl <<'EOF2'
TITLE:   test
FCM: NON-DROP FRAME
001  AX V     C        00:00:04:05 00:00:04:14 01:00:00:00 01:00:00:09
* FROM CLIP NAME:  plain.mp4
002  AX V     C        00:00:04:14 00:00:04:14 01:00:00:09 01:00:00:09
002  AX V     D    010 00:00:08:08 00:00:08:18 01:00:00:09 01:00:00:19
* FROM CLIP NAME:  plain.mp4
* TO CLIP NAME:  plain.mp4
003  AX AA    C        00:00:10:00 00:00:12:00 01:00:00:19 01:00:02:19
EOF2
rmedia clip plain.mp4 --list cuts.edl --dry-run   # 2 clips; skipped: event 002 outgoing, event 003 audio only
```

Expect: clip 2 is marked `dissolve 10`; a `FCM: DROP FRAME` copy of the file is refused for the
25 fps source.

## Story 4: YouTube text and LosslessCut CSV

```bash
printf '0:00 Intro\n0:20 Setup\n0:45 Result\n' > yt.txt
rmedia clip plain.mp4 --list yt.txt --list-kind youtube --dry-run   # 0–20, 20–45, 45–60
rmedia clip plain.mp4 --list yt.txt --dry-run                        # read as a clip list: errors (FR-011)
printf 'Start,End,Name\n1.5,4,"a, ""b"""\n50,,Last\n' > llc.csv
rmedia clip plain.mp4 --list llc.csv --dry-run                       # auto: losslesscut; "a, \"b\"" and 50–end
```

## SC-004: malformed input

`cargo test -p rmedia-core cutlist` runs the table-driven parser tests for every format: bad
times, wrong order, unknown fields, bad encodings, oversized files. Each is refused before
planning, with its file and line.

## SC-005: nothing changes for today's inputs

```bash
cargo test --workspace        # every 001–005 test unchanged
```

Plus `plan_unchanged_for_clock_times`: a 0.5.0 clip list and manifest give the same plan
(apart from the added `origin` key) as before.

## SC-006: CLI = desktop

`apps/desktop/src-tauri` `bridge.rs` test: the same chapters, EDL, YouTube, LosslessCut and
timecode inputs through `load_cut_list`/`cut_by_chapters` + `plan` and through the CLI give the
same starts, ends, names and order. Desktop by hand (Xvfb as in 005): **Cut by chapters…**,
**Import cut list…**, and a timecode in a time field.

## SC-007: owner check (real editors)

Export a short timeline as CMX3600 from DaVinci Resolve and from Premiere (one NDF, one DF on
29.97 footage), and a CSV from the current LosslessCut. Import each with `--dry-run`, then cut
in accurate mode, and compare the first and last frame of each output with the editor's in and
out points. Record the results in `checklists/validation.md`; any difference from research R4
becomes a fix before 0.6.0. Still UNCONFIRMED until this check: how Resolve and Premiere write
reels, `FROM CLIP NAME` and drop-frame separators; whether LosslessCut's seconds export writes
`undefined` for an open end.
