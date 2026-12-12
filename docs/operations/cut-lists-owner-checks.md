# Cut Lists Owner Checks (Runbook)

This runbook covers the 0.6.0 (feature 006, cut lists) check that CI cannot run: **SC-007**,
cut lists exported by real editing tools. CI tests EDLs and CSVs written to match the published
formats; this check shows that files exported by the real tools import without changes and cut
at the editor's in and out points, to the frame. You need DaVinci Resolve or Adobe Premiere Pro
(both if you have them) and the current LosslessCut release. Allow about 45 minutes.

| Part | What it proves |
|---|---|
| [2](#2-make-the-test-videos) | Two test videos show their own timecode and frame number on every frame |
| [3](#3-edl-from-an-editor) | A non-drop-frame and a drop-frame EDL from Resolve or Premiere import unchanged and cut at the editor's frames |
| [4](#4-losslesscut-csv) | A CSV from the current LosslessCut imports unchanged and cuts at its segment frames |
| [5](#5-optional-a-real-project) | Optional: an EDL from a real edit of your own footage |

These questions are still open: how Resolve and Premiere fill reels, `* FROM CLIP NAME:` and the
drop-frame separator, and whether LosslessCut writes `undefined` for an open end (research R4
and R8 in `specs/006-cut-lists/research.md`). Record the raw files for each one. If an export
doesn't import, or a clip is off by a frame, the maintainer fixes it before the `v0.6.0` tag.

## 1. What to Test

Use the CLI from the `release.yml` artifacts for the commit under test, or a build of `main` with
the bundled engine. The archive has `rmedia-ffmpeg` next to `rmedia`, and the commands below use
it to make the test videos and read frames back. Check the version:

```bash
rmedia --version            # rmedia 0.6.0
rmedia clip --help | grep -E -- '--list-kind|--edl-source|--start-timecode'
```

On Windows, run the commands in PowerShell from the archive folder, use `.\rmedia.exe` and
`.\rmedia-ffmpeg.exe`, and put each command on one line, without the trailing `\`.

## 2. Make the Test Videos

Each test video shows its timecode and frame number in large text on every frame, so a cut frame
shows where it came from:

- `tc-ndf.mov`: 25 fps, start timecode `01:00:00:00`, 2 minutes.
- `tc-df.mov`: 29.97 fps drop-frame, start timecode `01:00:00;00`, 2 minutes. The drops at
  minute 1 (`01:00:59;29` is followed by `01:01:00;02`) are inside it.

```bash
rmedia-ffmpeg -y -f lavfi -i "testsrc2=size=1280x720:rate=25:duration=120" \
  -f lavfi -i "sine=frequency=440:duration=120" \
  -vf "drawtext=timecode='01\:00\:00\:00':rate=25:fontsize=64:fontcolor=white:box=1:boxcolor=black@0.8:x=40:y=40,drawtext=text='frame %{frame_num}':fontsize=48:fontcolor=white:box=1:boxcolor=black@0.8:x=40:y=140" \
  -timecode "01:00:00:00" -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest tc-ndf.mov

rmedia-ffmpeg -y -f lavfi -i "testsrc2=size=1280x720:rate=30000/1001:duration=120" \
  -f lavfi -i "sine=frequency=440:duration=120" \
  -vf "drawtext=timecode='01\:00\:00\;00':rate=30000/1001:fontsize=64:fontcolor=white:box=1:boxcolor=black@0.8:x=40:y=40,drawtext=text='frame %{frame_num}':fontsize=48:fontcolor=white:box=1:boxcolor=black@0.8:x=40:y=140" \
  -timecode "01:00:00;00" -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest tc-df.mov
```

On Windows, if the text step fails with a font error, add
`:fontfile='C\:/Windows/Fonts/arial.ttf'` after `drawtext=` in both `drawtext` filters, for
example `drawtext=fontfile='C\:/Windows/Fonts/arial.ttf':timecode=…`.

Check that rmedia sees the start timecode:

```bash
rmedia clip tc-df.mov -s 01:00:10\;00 -e 01:00:12\;15 --mode accurate --dry-run
#      as written: 01:00:10;00 (frame 300) → 01:00:12;15 (frame 375)
```

## 3. EDL from an Editor

Do this in Resolve, Premiere or both, once for `tc-ndf.mov` and once for `tc-df.mov`. Use a
**new project and timeline at the video's own rate**: 25 fps for `tc-ndf.mov`, and 29.97 fps
**drop-frame** for `tc-df.mov`. In Resolve, set the drop-frame timecode option in the project
settings before you import the video. In Premiere, choose drop-frame in the sequence settings.

1. Import the video and check that the editor shows its source timecode starting at
   `01:00:00:00` (`01:00:00;00` for drop-frame).
2. Put four pieces of it on a video track, with source in and out points you choose. Include:
   - **a** a piece in the first 10 seconds;
   - **b** a piece that starts on an odd frame, for example `01:00:21:13` (`01:00:21;13`);
   - **c** for `tc-df.mov`, a piece that crosses minute 1, for example `01:00:58;00` to
     `01:01:03;00`;
   - **d** a cross dissolve between two pieces.
3. Write down each piece's **source in** and **source out** as the editor shows them, plus the
   last frame the editor shows inside each piece.
4. Export the timeline as a CMX 3600 EDL. In Resolve: **File › Export › Timeline…**, format
   **EDL**. In Premiere: **File › Export › EDL…**, with **32 character names** and video only (or
   with audio, too: audio events are skipped). Save it next to the video as `resolve-ndf.edl`,
   `resolve-df.edl`, `premiere-ndf.edl` or `premiere-df.edl`.
5. Run the dry run, then cut:

   ```bash
   rmedia clip tc-df.mov --list resolve-df.edl --mode accurate --dry-run
   rmedia clip tc-df.mov --list resolve-df.edl --mode accurate -o sc007-resolve-df
   ```

   `auto` must recognise the file as an EDL without `--list-kind`. Record the dry run's `plan:`
   line, each `as written:` line and every `skipped:` line.
6. For each clip, read back its first and last frame:

   ```bash
   rmedia-ffmpeg -v error -y -i CLIP -frames:v 1 first.png
   rmedia-ffmpeg -v error -y -sseof -0.5 -i CLIP -update 1 last.png
   ```

   Pass for a piece when:
   - the first frame shows the editor's source in;
   - the last frame shows the frame before the editor's source out (an EDL's out point is
     exclusive), which is the last frame the editor showed inside the piece;
   - the dissolve's incoming piece (**d**) is cut over its full source range, and its dry-run line
     says `dissolve` with the length.

If the import fails, keep the EDL and the full error. The most likely causes are a reel or clip
name rmedia doesn't match (`--edl-source` names the source to use), or a drop-frame separator
rmedia doesn't expect.

## 4. LosslessCut CSV

Use the current LosslessCut release; record its version (**Help › About**).

1. Open `tc-ndf.mov` and mark three segments with in and out points on frames you can read from
   the burned-in text. Leave the last segment's end open (no out point), if LosslessCut lets you.
2. Export the segments three times, as CSV in seconds, as CSV in the human-readable form, and as
   CSV in frames. Save them as `llc-seconds.csv`, `llc-human.csv` and `llc-frames.csv`.
3. Open each file in a text editor and record its first two lines and how the open end is
   written (empty, or `undefined`).
4. Run each export:

   ```bash
   rmedia clip tc-ndf.mov --list llc-seconds.csv --mode accurate --dry-run
   rmedia clip tc-ndf.mov --list llc-human.csv --mode accurate --dry-run
   rmedia clip tc-ndf.mov --list llc-frames.csv --list-kind losslesscut-frames --mode accurate --dry-run
   ```

   `auto` must recognise the first two as LosslessCut CSVs. Frame exports need
   `--list-kind losslesscut-frames`, because their numbers look like seconds.
5. Cut one of them with `-o sc007-llc` and read back each clip's first and last frame as in
   part 3. Pass when each clip starts on the segment's start frame, ends on the frame before its
   end (or at the end of the video for the open end), and all three exports give the same frames.

## 5. Optional: a Real Project

If you have a finished edit of your own footage, export its EDL and run part 3, steps 5 and 6,
on the source video. Camera footage often has a start timecode other than `01:00:00:00`; record
it from the dry run's `plan:` line.

## Results Sheet

Copy this, fill it in, and send it back with the EDL and CSV files. The maintainer copies it into
`docs/operations/cut-lists-owner-checks-results.md` and
`specs/006-cut-lists/checklists/validation.md` (SC-007), and updates research R4 and R8.

```text
Date:                          
rmedia version / OS:           
Editor + version (Resolve / Premiere):  
LosslessCut version:           

EDL NDF (tc-ndf.mov), editor:  
  imports without changes:     
  plan line:                   
  a  editor in/out:            first/last frame shown:
  b  editor in/out:            first/last frame shown:
  d  editor in/out:            first/last frame shown:   dissolve shown:
  skipped lines:               
EDL DF (tc-df.mov), editor:    
  imports without changes:     
  plan line:                   
  a  editor in/out:            first/last frame shown:
  b  editor in/out:            first/last frame shown:
  c  editor in/out:            first/last frame shown:
  d  editor in/out:            first/last frame shown:   dissolve shown:
  skipped lines:               
  DF separator in the file (; : .):
LosslessCut CSV:               
  first two lines (seconds):   
  open end written as:         
  seconds / human / frames import:
  clips match segment frames:  
Optional real project:         
Notes:                         
```

## Related

- [CLI Guide › Cut by Chapters or a Cut List](../user/cli-guide.md#cut-by-chapters-or-a-cut-list)
- [File Formats › Cut Lists](../api/file-formats.md#cut-lists)
- [Release notes 0.6.0](../releases/0.6.0.md)
