# Troubleshooting rmedia

Each entry below starts with the message or behaviour you see, then gives the cause and the fix.
Messages are quoted exactly as rmedia prints them. Parts in angle brackets, such as `<path>`, stand
for values that change.

On the command line, rmedia adds `error:` or `warning:` at the start of a message. When the problem
is in a particular file, the message includes its location: `command line`, a clip-list line
(`highlights.txt:4`), or a manifest entry (`jobs.json:videos[1].input`). In the desktop app, the
same messages appear in a pop-up message, in the **Fix these before running:** box, or next to a
clip in the run panel.

**Contents**

* [Video engine](#video-engine)
* [Desktop app: files and folders](#desktop-app-files-and-folders)
* [Desktop app: playback](#desktop-app-playback)
* [Clip timing](#clip-timing)
* [Smart cut](#smart-cut)
* [Cut lists and timecode](#cut-lists-and-timecode)
* [Output files](#output-files)
* [Warnings that do not stop the clip](#warnings-that-do-not-stop-the-clip)
* [Input errors (nothing was cut)](#input-errors-nothing-was-cut)
* [Clips that fail while cutting](#clips-that-fail-while-cutting)
* [Folders and scanning](#folders-and-scanning)
* [Installation](#installation)
* [Fit a Reddit video](#fit-a-reddit-video)
* [Building from source](#building-from-source)

---

## Video Engine

### Video engine missing or too old

You see one of these messages. On the command line the exit code is `4`, and `rmedia doctor` ends
with `status:   NOT READY`. In the desktop app, the top bar shows
**● Video engine missing — fix in Settings**.

```text
ffmpeg not found: not bundled with rmedia and not on PATH (use --ffmpeg PATH)
```

```text
ffprobe not found: not bundled with rmedia and not on PATH (use --ffprobe PATH)
```

```text
<path> does not exist
```

```text
ffmpeg <version> is too old; version 6.0 or newer is required
```

```text
<path> did not report an ffmpeg version
```

#### Cause

rmedia needs FFmpeg and FFprobe, version 6.0 or newer. It looks for them in this order:

1. `--ffmpeg` / `--ffprobe` options, or the engine chosen in the app's **Settings**;
2. the `RMEDIA_FFMPEG` / `RMEDIA_FFPROBE` environment variables;
3. `rmedia-ffmpeg` / `rmedia-ffprobe` in the same folder as the program;
4. `ffmpeg` / `ffprobe` on your `PATH`.

The messages mean:

* **`not found`**: none of these places had the program. For example, the bundled copy was removed,
  or you are running an `rmedia` binary on its own, without the files that come with it.
* **`<path> does not exist`**: a path given with `--ffmpeg`/`--ffprobe`, an environment variable,
  or **Settings** points to a missing file.
* **`too old`**: the FFmpeg that was found is older than 6.0. This usually happens when rmedia
  falls back to an old system FFmpeg.
* **`did not report an ffmpeg version`**: the file is not FFmpeg.

#### Resolution

1. Run `rmedia doctor` to see which programs rmedia found and where they came from.
2. Make sure `RMEDIA_FFMPEG` and `RMEDIA_FFPROBE` are not set to old or wrong paths.
3. In the desktop app, open **Settings**. If **Use automatic** is shown, select it to go back to the
   bundled engine.
4. If the bundled engine is missing, reinstall rmedia. For the command-line archive, keep
   `rmedia-ffmpeg` and `rmedia-ffprobe` in the same folder as `rmedia`.
5. Or point rmedia to FFmpeg 6.0 or newer: use `--ffmpeg <path> --ffprobe <path>`, or in the app use
   **Settings › Video engine › Choose ffmpeg…**.

#### Verify the fix

`rmedia doctor` ends with `status:   ready`, and the app no longer shows
**● Video engine missing — fix in Settings**.

### "the ffmpeg build lacks the `<encoder>` encoder needed for accurate mode"

```text
the ffmpeg build lacks the libx264 encoder needed for accurate mode
```

Or, from `rmedia doctor`:

```text
problem:  no encoders for accurate mode (fast mode still works)
```

#### Cause

Accurate mode re-encodes video. It needs `libx264` and `aac` for MP4, M4V, MOV, MKV and TS output,
and `libvpx-vp9` and `libopus` for WebM output. The FFmpeg in use does not include them. This
usually happens with a system FFmpeg or one you chose yourself, not with the bundled engine. On the
command line the exit code is `4`.

#### Resolution

1. Run `rmedia doctor` and look at the `encoder:` lines and the
   `accurate mode can write:` line.
2. Choose one:
   * Use fast mode for these clips.
   * Choose an output format that your FFmpeg can encode, with `--container` (for example
     `--container webm` if only the VP9 and Opus encoders are present).
   * Switch to the bundled engine or a full FFmpeg build (see the previous entry).

#### Verify the fix

`rmedia doctor` lists the format you need after `accurate mode can write:`.

### "choose the ffmpeg program (ffprobe must be in the same folder)"

```text
choose the ffmpeg program (ffprobe must be in the same folder)
```

```text
<path> was not found next to ffmpeg
```

#### Cause

In **Settings › Video engine › Choose ffmpeg…**, you chose a file whose name does not end in
`ffmpeg`, or there is no matching `ffprobe` program in the same folder.

#### Resolution

Choose the `ffmpeg` program itself (`ffmpeg.exe` on Windows), from a folder that also contains
`ffprobe`.

---

## Desktop App: Files and Folders

### "was not opened in rmedia (use Add files/folder or drag it in)"

```text
<path> was not opened in rmedia (use Add files/folder or drag it in)
```

#### Cause

For security, the desktop app only reads files that you chose yourself in this session:

* with **Add videos** or **Add folder** (including the videos found inside the folder);
* by dragging them onto the window;
* by passing them on the command line when the app starts;
* as videos listed in a manifest you opened with **Open manifest…**.

Any other path is refused. This can happen when a queue or manifest refers to a video that you did
not open in this way, or when a manifest lists a file that does not have a video file extension.

#### Resolution

1. Add the file or its folder with **Add videos**, **Add folder**, or by dragging it in.
2. Try the action again.

### "is outside the folders you chose; pick the output folder in Settings"

```text
<output path> is outside the folders you chose; pick the output folder in Settings
```

This appears in the **Fix these before running:** box, and nothing runs.

#### Cause

The desktop app writes clips only:

* next to the source video (the default `clips` folder, or sub-folders created by the file name
  pattern), or
* inside a folder you chose (with **Add folder** in this session, or **Choose…** in **Settings**; an
  output folder saved in **Settings** stays allowed after a restart).

The planned output is somewhere else. This usually happens when a manifest opened with
**Open manifest…** sets an `output_dir` that you have not chosen in the app.

#### Resolution

1. Open **Settings**.
2. Next to **Output folder**, select **Choose…** and pick the folder again (or select **Reset** to
   use the `clips` folder next to each video).
3. Select **Save**, and then select **Run** again.

If the folder comes from a manifest, you can also add that folder with **Add folder**.

### "open the clip list with Import cut list…" / "open the manifest with Open manifest…"

```text
open the clip list with Import cut list…
```

```text
open the manifest with Open manifest…
```

```text
choose a .json or .csv manifest
```

#### Cause

Clip lists and manifests can only be read when you open them with the matching button. A manifest
must end in `.json` or `.csv`.

#### Resolution

Use **Import cut list…** (in the **Queue** header) for clip lists and other cut lists, and
**Open manifest…** (in the **Sources** header) for manifests.

### "Select a source first"

You selected **Import cut list…** but no video is selected and the queue is empty. Add a video, select
it in **Sources**, and import the list again.

### "plan not found; plan the queue again"

```text
plan not found; plan the queue again
```

The run could not find the checked plan it was given, for example because it was already used.
Select **Run** again.

---

## Desktop App: Playback

### The player shows "Preview copy" or "Still frames"

The label next to the file name says **Preview copy** or **Still frames** instead of **Original**,
or the player shows:

```text
Preparing a preview copy for this format… <n>%
```

```text
Playback isn't available for this file here; showing exact still frames.
```

#### Cause

The app's player uses the system web engine: WebView2 on Windows and WebKitGTK on Linux. That engine
plays only some formats. rmedia plays the original file directly only for:

* MP4, M4V or MOV files with H.264 video and AAC audio (or no audio);
* WebM files with VP8, VP9 or AV1 video and Opus or Vorbis audio (or no audio).

For anything else, or if direct playback fails, rmedia makes a lightweight **preview copy**, first
in H.264/MP4 and then, if that cannot play, in VP8/WebM. If neither works, it shows exact **still
frames** that you can scrub through but not play.

On Linux, WebKitGTK uses GStreamer plugins to decode video. If the H.264 decoder plugin is missing,
H.264 files cannot play directly and the VP8 preview copy is used instead.

**Clips are always cut from the original file.** The playback mode does not affect the result.

#### Resolution

You do not need to do anything. If you want to improve playback:

1. On Debian/Ubuntu, make sure these packages are installed: `gstreamer1.0-plugins-base`,
   `gstreamer1.0-plugins-good`, `gstreamer1.0-libav`. The `.deb` package depends on them.
2. The AppImage includes its own GStreamer. If playback still fails there, try the `.deb` package
   on Debian/Ubuntu.
3. To avoid waiting for a preview copy, select **Use still frames instead**.
4. If preview copies are being made again and again, increase **Settings › Performance ›
   Preview cache (MB)**. Older copies are removed when the cache is full.

> **Unverified:** The GStreamer package list comes from the `.deb` dependencies, and the AppImage
> setting `bundleMediaFramework` is in `tauri.conf.json`. Which plugins each Linux distribution
> needs was not tested.

### "Can't open this video"

The player shows **Can't open this video**, followed by a message, and a **Retry** button.

#### Cause

rmedia could not read the file or prepare it for preview. The message under the title gives the
reason: often one of the read errors listed under
[Clips that fail while cutting](#clips-that-fail-while-cutting), or
[… was not opened in rmedia](#was-not-opened-in-rmedia-use-add-filesfolder-or-drag-it-in).

#### Resolution

1. Read the message, and fix the problem it describes (for example, a missing or damaged file).
2. Select **Retry**.

### "libEGL warning: DRI3 error: Could not get DRI3 device"

Linux. When the desktop app starts, the terminal shows:

```text
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
```

#### Cause

The message comes from Mesa, the system graphics library, not from rmedia. The X server has no
DRI3 support, so Mesa cannot reach the graphics card and draws the app's window on the CPU
instead. This is common in virtual machines and remote sessions: the desktop runs on a virtual
display adapter (QXL, virtio or VMware SVGA) or over VNC, xrdp or X forwarding, even when an
NVIDIA card is passed through to the machine. The NVIDIA driver never prints this message, so
seeing it means the card is not drawing the desktop.

Only the window and the player are affected: they work, but use more CPU, and playback of large
files may stutter. Cutting, GIF export and encoding run in the video engine, a separate program,
and the AI upscaler talks to the graphics card through Vulkan, so neither is affected.

#### Resolution

Nothing is needed if the app looks and plays normally. To check what draws the desktop:

```bash
lspci -k | grep -EA3 'VGA|3D'              # which adapter and driver drive the display
xdpyinfo -queryExtensions | grep -i dri3   # no output: the X server has no DRI3
glxinfo -B | grep -E 'vendor|renderer'     # "llvmpipe" means software rendering
rmedia doctor                              # the AI upscaler should still list the NVIDIA card
```

`glxinfo` is in the `mesa-utils` package.

* To hide the message, start the app with `LIBGL_ALWAYS_SOFTWARE=1`. This uses the same CPU
  rendering without first trying DRI3.
* If the window stays blank or white, or the app closes at start, start it with
  `WEBKIT_DISABLE_DMABUF_RENDERER=1`. If that does not help, also set
  `WEBKIT_DISABLE_COMPOSITING_MODE=1`.
* For a graphics-card-drawn window in a virtual machine, the X session must run on the card
  itself (for example, a passed-through NVIDIA card driving X, with a remote desktop such as
  NICE DCV or Sunshine), or the hypervisor must provide 3D (virtio-gpu with virgl or Venus).

> **Unverified:** The environment variables are WebKitGTK and Mesa settings. They were not tested
> on the reporting virtual machine.

---

## Clip Timing

### The clip starts before the time I chose (fast mode)

On the command line, the result line shows different actual and requested times:

```text
✓ <output>  (actual 00:00:10.000 → 00:00:20.080, requested 00:00:10.500 → 00:00:20.000)
```

A dry run shows:

```text
fast mode starts at the keyframe at 00:00:04.000 (00:00:01.000 early)
```

In the desktop app, the clip's row in the run panel shows **Starts on the keyframe at <n> s**.

#### Cause

This is expected in fast mode. Fast mode copies the video without re-encoding, so a clip must begin
on a keyframe (a complete picture stored in the video). rmedia uses the keyframe **at or before** your
start time. The end can also move slightly. See
[Fast mode and accurate mode](getting-started.md#fast-mode-and-accurate-mode).

rmedia reports the difference when the start or end moves by more than 0.05 seconds.

#### Resolution

* If the extra footage is acceptable, do nothing.
* For a frame-exact start and end, use accurate mode: `--mode accurate` on the command line, or
  **Frame-accurate** in the app (in **Settings** or the video's queue options).
* Run with `--dry-run` first to see where each fast-mode clip will start.

#### Verify the fix

In accurate mode the result line shows no `actual … requested …` note.

### "no keyframe found before …; use --mode accurate for this clip"

```text
no keyframe found before 00:00:01.000; use --mode accurate for this clip
```

#### Cause

Fast mode could not find a keyframe at or before the start time, so it cannot copy the clip without
re-encoding. Nothing is cut (exit code `3`).

#### Resolution

Cut this clip in accurate mode (`--mode accurate`, or **Frame-accurate** in the app).

---

## Smart Cut

Smart mode (`--mode smart`, **Smart** in the app; added in 0.4.0) copies the middle of a clip and
re-encodes only its ends. When it cannot do that safely, it cuts the clip in accurate mode
instead, so you still get the exact clip you asked for; only the speed and the copied share
change.

### "smart cut not possible: <reason>; cutting in accurate mode"

```text
warning: match_001_00-00-03.320_00-00-20.720.mp4: smart cut not possible: the video has a variable frame rate; cutting in accurate mode
✓ /home/me/clips/match_001_00-00-03.320_00-00-20.720.mp4  (accurate (smart fallback: vfr))
```

In the desktop app the same reason appears in orange under the timeline, and the run panel
shows **Accurate (smart fallback: vfr)**.

#### Cause

The reason names what stopped smart cut. The code in brackets is what JSON output and the run
panel show.

| Reason | Code | What to do |
|---|---|---|
| the engine has no H.264 encoder (libx264) | `encoder_missing` | Use the bundled engine, or an FFmpeg built with libx264. `rmedia doctor` shows `smart cut: unavailable — …` |
| the video is not H.264; smart cut handles H.264 only | `codec` | Nothing to fix: HEVC, AV1, VP9 and other codecs are cut in accurate mode. Use fast mode if a keyframe start is good enough |
| smart cut handles mp4, mov, mkv and ts files only | `container` | The source or the output format is something else (for example WebM or AVI). Choose an mp4, mov, mkv or ts output with `--container` if the source is one of these |
| the video's H.264 profile is not Baseline, Main or High | `profile` | High 10, High 4:2:2 and similar profiles cannot be matched; accurate mode is used |
| the video is not 8-bit 4:2:0 (for example 10-bit or 4:2:2) | `pixel_format` | Accurate mode converts to 8-bit. Use fast mode to keep 10-bit or HDR |
| the video is interlaced | `interlaced` | Accurate mode is used |
| the video has a variable frame rate | `vfr` | Common in phone and screen recordings. Accurate mode is used |
| the video's rotation cannot be kept in the output | `rotation` | The source has a rotation tag the output cannot carry. Accurate mode is used |
| the range holds no complete group of pictures (it is too short) | `no_full_gop` | The clip is shorter than the distance between two keyframes, so there is nothing to copy. Make the range longer, or let it be cut in accurate mode (it is short, so this is quick) |
| the video has open GOPs (frames that depend on the previous GOP) | `open_gop` | Some encoders (x264 with `open-gop`, many broadcast recordings) write these. Moving the start or the end to another keyframe can avoid the open one; otherwise accurate mode is used |
| the video's size or pixel format changes at a cut point | `params_changed` | Found after the ends were encoded; the job is redone in accurate mode |
| the joined clip failed the seam check | `seam_check` | Found after the join, or when one of the steps that make the parts fails: rmedia redoes the job in accurate mode rather than keep a clip that may not play. The log (`-v`, or `logs/desktop.log`) says which step. If this happens with an ordinary H.264 file, please report it |

#### Resolution

Nothing is required: the clip is correct. To know in advance, run the command with `--dry-run`
(it prints `smart → accurate: <reason>`), or look at the line under the timeline in the app. If
you would rather stop than wait for an accurate encode, use `--no-smart-fallback`, below.

### "smart cut not possible: <reason>" (with `--no-smart-fallback`)

```text
error: command line: smart cut not possible: the video has open GOPs (frames that depend on the previous GOP)
```

#### Cause

Strict smart mode (`--no-smart-fallback`, `"smart_fallback": false` in a manifest, or **Only
smart (no fallback)** / **Smart only** in the app) does not fall back. A reason found while
planning stops the whole run before anything is written (exit code `3`, `SMART_UNAVAILABLE`). A
`params_changed` or `seam_check` found while cutting fails that clip (exit code `1`); the other
clips still run.

#### Resolution

See the reason in the table above. Remove `--no-smart-fallback` (or untick the option) to let
those clips be cut in accurate mode, or remove the clip from the run.

### "smart cut does not apply: the clip is re-encoded for upscaling/GIF"

This note appears when smart mode is chosen for a clip that is also upscaled (`--upscale`) or
made into a GIF (`--gif`). Those re-encode every frame anyway, so the clip runs as accurate. It
is not an error.

---

## Cut Lists and Timecode

These problems come from chapters, cut lists (YouTube chapter text, EDLs, LosslessCut CSVs), SMPTE
timecode and frame numbers, added in 0.6.0. Nothing is cut until every problem is fixed (exit 3,
or 5 for missing chapters). See [Cut by chapters or a cut list](cli-guide.md#cut-by-chapters-or-a-cut-list).

### "has no chapters"

```text
error: command line: /home/me/plain.mp4 has no chapters; skipped
```

#### Cause

`--chapters` (or **Cut by chapters…**) was used on a video without embedded chapters. With
several inputs, the ones without chapters are skipped with a warning and the rest are cut. When no
input has chapters, nothing is cut and `rmedia` exits with code `5`.

#### Resolution

1. Check for chapters in your video player's chapter menu, or list them with
   `rmedia clip <file> --chapters --dry-run`.
2. If the chapters exist only as text (for example in a YouTube description), save them to a file
   and run `rmedia clip <file> --list chapters.txt --list-kind youtube`.

### Timecode and frame number errors

```text
error: command line: 00:00:10:25: frame 25 doesn't exist at 25 frames per second (00 to 24)
error: command line: drop-frame timecode (with ';') exists only at 29.97 and 59.94 fps; this video counts 25 frames per second, so write ':' before the frames
error: command line: 00:01:30:00 is before the video's start timecode 01:00:00:00 (use --start-timecode none to count from 00:00:00:00)
```

#### Cause

Timecode and frame numbers are counted against the video:

- The frames field must be below the frame rate: `00` to `24` at 25 fps, `00` to `29` at 29.97.
- A `;` before the frames means drop-frame timecode, which exists only at 29.97 and 59.94 fps.
  Drop-frame timecode also skips some labels, so `00:01:00;00` doesn't exist at 29.97.
- Timecode counts from the video's start timecode. Cameras and editors often start at
  `01:00:00:00`, so `00:01:30:00` comes before the video.

#### Resolution

- Use a frame number that exists, or a clock time (`00:00:10.500`).
- At 25, 24 or 30 fps, write `:` before the frames.
- Write timecode in the same kind as the video's start timecode: with `;` when it is drop-frame
  (`01:00:00;00`), with `:` when it isn't. rmedia refuses a mix, because the two count labels
  differently and the clip would land seconds away:
  `01:00:01:00 is non-drop-frame timecode but the video's start timecode 01:00:00;00 is drop-frame: write it with ';' before the frames, or set the start with --start-timecode`.
- To count from zero instead of the video's start timecode, add `--start-timecode none`. To count
  from another start, give it: `--start-timecode 01:00:00:00`.
- In a shell, quote drop-frame timecode: `-s '00:09:59;28'`. Without the quotes the shell treats
  `;` as the end of the command.

### EDL errors

```text
error: command line: /home/me/cuts.edl is drop-frame (FCM: DROP FRAME), but /home/me/plain.mp4 is 25.000 fps: drop-frame exists only at 29.97 and 59.94 fps
error: command line: every event of /home/me/cuts.edl falls outside /home/me/plain.mp4 (start timecode 00:00:00:00); if the editor gave the video another start timecode, set it with --start-timecode
error: command line: no event of /home/me/cuts.edl is for plain.mp4; its sources are "clipA.mov", "clipB.mov" (pick one with --edl-source)
error: command line: /home/me/cuts.edl is FCM: NON-DROP FRAME, but the video's start timecode 01:00:00;00 is drop-frame: export the EDL in drop-frame, or set the start with --start-timecode
```

#### Cause

- The EDL was exported in drop-frame for a video that has no drop-frame rate, usually because
  the editor's timeline rate differs from the video's.
- An EDL's source times are the video's own timecode. Editors give a file without timecode the
  start `01:00:00:00`, so its events read as an hour past the end of a video without a timecode
  tag.
- The EDL cuts several sources, and none of them is named like the video.
- The EDL's `FCM` (drop-frame or not) differs from the video's start timecode, so its labels
  can't be counted from that start.

#### Resolution

- Export the EDL again with the timeline at the video's frame rate, or in non-drop-frame.
- Add `--start-timecode 01:00:00:00` (or the start the editor showed for the clip). In a
  manifest, set `"start_timecode": "01:00:00:00"` on the video.
- Export the EDL in the video's kind of timecode, or give the start in the EDL's kind with
  `--start-timecode`.
- Add `--edl-source <name>` with one of the listed names. In the app, choose it in the
  **EDL source** list.

### A YouTube chapter list fails with "invalid time"

```text
error: /home/me/chapters.txt:1: invalid time "Intro": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s
```

#### Cause

`rmedia` never guesses YouTube chapter text, so the file was read as a clip list.

#### Resolution

Add `--list-kind youtube`. In the app, choose **YouTube chapters** under **Kind**. LosslessCut CSVs
of frame numbers need `--list-kind losslesscut-frames` (**LosslessCut CSV (frames)**) the same way.

---

## Output Files

### "skipped: output already exists"

```text
- <output> skipped: output already exists
```

In the desktop app, the clip shows **Skipped** with `output already exists`. A dry run shows
`would skip (output already exists)`.

#### Cause

A file with the planned name already exists. By default rmedia never overwrites an existing file,
so it skips the clip. This often happens when you run the same job twice. A skipped clip does not
count as a failure, so the exit code stays `0`.

A related message, `output appeared while the clip was being made`, means another program created
the file while rmedia was cutting. rmedia skipped the clip rather than overwrite that file.

#### Resolution

Choose one:

* Keep the existing file. Nothing needs to be done.
* Save the new clip under a numbered name: `--on-exists rename`, or **Settings › New clips ›
  If the file exists › Add a number**.
* Replace the existing file: `--on-exists overwrite`, or **Replace it** in **Settings**. rmedia
  warns `existing output will be replaced`.
* Use a different output folder (`-o`) or file name pattern (`--name`).

### "two clips would write …"

```text
two clips would write <path>; use a name template with {index} or --on-exists rename
```

#### Cause

Two clips in the same run would get the same file name, for example because the `--name` pattern
does not include `{index}`, a time, or a clip name. Nothing is cut.

#### Resolution

Add `{index}`, `{index:03}`, `{range}` or `{name-or-range}` to the file name pattern, or use
`--on-exists rename`.

### "output … would overwrite a source video"

```text
output <path> would overwrite a source video
```

#### Cause

The planned output path is one of the source videos in this run. rmedia never writes over a source
file. Nothing is cut.

#### Resolution

Use a different output folder or file name pattern.

### No temporary files after a cancelled or failed run

This is expected. Clips are written to hidden temporary files (named like
`.<name>.rmedia-<id>-<n>.part`) and are given their final name only after they have been checked. A
cancelled or failed clip leaves nothing behind. If rmedia was stopped suddenly (for example, by a
second `Ctrl-C` or a power cut) and a `.part` file remains, the next run removes it.

---

## Warnings That Do Not Stop the Clip

These warnings appear in a dry run, before the run starts (command line), and next to the clip in
the app. The clip is still cut.

### "accurate mode cannot write .… ; writing .mp4 instead"

```text
accurate mode cannot write .avi; writing .mp4 instead (choose --container to override)
```

**Cause:** Accurate mode can re-encode only into MP4, M4V, MOV, MKV, TS and WebM. For other source
formats (for example AVI, WMV, FLV, MPEG), it writes MP4.

**Resolution:** Nothing is required. To choose the output format yourself, use `--container`, for
example `--container mkv`. To keep the original format, use fast mode.

### "unknown container .…; writing .mkv"

```text
unknown container .<ext>; writing .mkv
```

**Cause:** rmedia does not recognise the source format's extension, so it writes MKV. If you ask
for an unsupported format with `--container`, rmedia instead stops with
`unsupported output container .<ext>`.

**Resolution:** Nothing is required, or choose a supported format with `--container` (for example
`mp4`, `mkv`, `mov`, `webm` or `ts`).

### "source is high bit depth …"

```text
source is high bit depth (yuv420p10le); accurate mode writes 8-bit 4:2:0 (HDR is not preserved — use fast mode to keep it)
```

**Cause:** The source uses 10-bit or higher video (often HDR). Accurate mode always writes standard
8-bit video, so colours and brightness can look different from the HDR original.

**Resolution:** Use fast mode to keep the original video exactly.

### Subtitles dropped

```text
1 subtitle stream(s) cannot be stored in .ts; dropped
```

```text
subtitle stream <n> (<codec>) cannot be stored in .mp4; dropped
```

```text
subtitles cannot be cut frame-accurately from this kind of source; dropped
```

**Cause:**

* The output format cannot store subtitles at all (for example TS or AVI), or cannot store this
  kind of subtitle. MP4, M4V, MOV and WebM keep only text subtitles. Image-based subtitles (such as
  DVD or Blu-ray subtitles) are dropped.
* In accurate mode, sources whose format does not support exact seeking (for example TS, AVI or
  MPEG files) are cut in a way that cannot include subtitles.

**Resolution:** To keep all subtitles, write MKV (`--container mkv`), which keeps every kind. For
the accurate-mode case, use fast mode if you need the subtitles. To silence the warning, remove
subtitles on purpose with `--no-subs` (or **No subtitles** in the app).

### "end … is past the end of the video"

```text
end 00:01:30.000 is past the end of the video; clip ends at 00:01:00.000
```

**Cause:** The end time is later than the video's length. The clip runs to the end of the video.

**Resolution:** Nothing is required. Use `end` as the end time if you mean the end of the video.

### "existing output will be replaced"

You chose `--on-exists overwrite` (or **Replace it**), and the output file exists. It will be
replaced when the new clip is complete.

---

## Input Errors (Nothing Was Cut)

On the command line, all of these stop the run before anything is cut, with exit code `3`. rmedia
reports every problem it finds at once, so you can fix them all before running again. In the app
they appear in the **Fix these before running:** box.

| Message | Cause | Resolution |
|---|---|---|
| `invalid time "<text>": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s` | A time is not in a format rmedia understands. | Use a format such as `90`, `1:30`, `00:01:30.500`, `1m30s`, `00:01:30:12` or `2262f`. See [Write times](cli-guide.md#write-times). |
| `invalid time "<text>": negative times are not allowed` | A time starts with `-`. | Use `0` or a positive time. |
| `missing end after "<start>" (use END, +DURATION or end)` | A clip-list line has a start but no end. | Add an end time, `+DURATION`, or `end`. |
| `the clip list contains no clips` | The clip list is empty or has only comments. | Add at least one clip line. |
| `not valid UTF-8 text` | The clip list is not saved as UTF-8. | Save the file as UTF-8. |
| `start (<time>) is at or beyond the end of the video (<length>)` | The start time is after the video ends. | Use an earlier start time. |
| `end (<time>) is not after start (<time>)` | The end is at or before the start. | Use a later end time. |
| `duration must be greater than zero` | The duration is `0`. | Use a positive duration. |
| `the video's duration is unknown; give an explicit end time` | rmedia cannot tell how long the video is, so `end` cannot be used. | Give an explicit end time or duration. |
| `audio track <n> does not exist (source has <count>)` | `--audio` names a track the video does not have. | Run `rmedia scan <file>` or check the audio list in the app, and use an existing track number. |
| `unsupported output container .<ext>` | `--container` names a format rmedia does not support. | Use a supported format such as `mp4`, `mkv`, `mov`, `webm` or `ts`. |
| `unknown placeholder {<name>} in name template "<template>"` | The `--name` pattern uses a placeholder that does not exist. | See [Name output files](cli-guide.md#name-output-files). |
| `name template "<template>" must produce a relative path without empty, '.' or '..' parts` | The pattern starts with `/`, contains `//`, or contains `.` or `..` parts. | Use a relative pattern such as `{source}/{index:03}.{ext}`. |
| `<path> is a playlist/stream description, not a video file` | The input is an `.m3u8`, `.m3u`, `.ffconcat` or `.sdp` file. | Use the video file itself. |
| `<path> has no video stream` | The file has only audio (or only cover art). | Use a video file. |
| `source not found: <path>` | The input file does not exist. In a batch manifest, relative paths are relative to the manifest's folder. | Correct the path. For batches, add `--continue-on-missing` to skip missing videos. |
| `<path>: manifest must be a .json or .csv file` | `rmedia batch` was given another kind of file. | Use a `.json` or `.csv` manifest. |
| `none of the manifest's videos exist` | With `--continue-on-missing`, every video was missing. | Check the paths in the manifest. |

A clip-list error is reported with the file and line number, for example:

```text
error: /home/me/highlights.txt:4: invalid time "1:7x": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s
```

> **Note:** Problems with the clip list file itself (bad times, missing ends) are reported first.
> Problems that need the video (such as an end before the start, or a start past the end of the
> video) are reported after the list has been read successfully.

---

## Clips That Fail While Cutting

A failed clip is marked `✗ <output> failed: <message>` on the command line, or **Failed** in the
app. The other clips continue, and the command-line exit code is `1`.

| Message | Cause | Resolution |
|---|---|---|
| `not enough disk space writing <path>` | The output drive is full. | Free up space or choose another output folder, and run again. |
| `cannot write output <path>: <reason>` | rmedia cannot create or write the output file or folder, for example because of permissions or a read-only drive. | Choose a folder you can write to (`-o`, or **Settings › New clips › Output folder**). |
| `cannot read media <path>: <reason>` | The video engine could not read the source. It may be damaged, incomplete, or not a video. `ffprobe timed out` means reading took more than 60 seconds. | Check that the file plays in another player. If the file is on a slow network drive, copy it locally first. |
| `ffmpeg failed: <message>` | FFmpeg reported an error while cutting. The message is the most specific line of FFmpeg's output. | Run with `-v` to see FFmpeg's full error output. Try accurate mode, or a different `--container`. |
| `output verification failed: the clip's video lasts <n> s but <n> s was requested; the source may be damaged or its timestamps unreliable` | In accurate mode, the finished clip was much shorter or longer than requested. rmedia discarded it. | The source may have damaged or unusual timestamps. Try fast mode, or re-save the source with another tool first. |
| `output verification failed: expected <n> streams, found <n>` or `output has no duration` | The finished clip did not pass rmedia's checks and was discarded. | Run with `-v` and check the source. Try a different `--container`. |

---

## Folders and Scanning

### "no input videos (folders contained no videos)"

```text
no input videos (folders contained no videos)
```

#### Cause

The folders you gave to `rmedia clip` contain no videos that rmedia accepts. Possible reasons:

* The files do not have a video file extension, or the video engine cannot read them. Run
  `rmedia -v scan <folder>` to list rejected files and the reasons.
* `--include`, `--exclude`, `--no-recursive` or `--max-depth` filtered them out.
* The files are hidden (add `--hidden`), symbolic links (add `--follow-symlinks`), or partial
  downloads.
* The videos are in a folder named `clips`, `upscaled` or `gifs`, rmedia's own output folders,
  which every folder scan skips. rmedia prints a `note: skipped … folder(s) named …` message in
  that case. Pass that folder directly to use its videos.

#### Resolution

Run `rmedia scan <folder>` with the same options. Its summary line shows how many files were
skipped and why, for example:

```text
2 video(s), 1 rejected (-v lists them); skipped 1 hidden, 1 temp, 0 symlink, 0 excluded, 0 online-only (0.0 s)
```

### "the output folder … is also a scanned input folder"

```text
the output folder <dir> is also a scanned input folder; clips would be mixed with the sources and picked up again. Use a sub-folder, e.g. -o <dir>/clips
```

#### Cause

With `rmedia clip <folder> -o <folder>`, the clips would be written into the folder being searched,
and would be picked up as sources on the next run.

#### Resolution

Use a sub-folder or a different folder for `-o`, as the message suggests.

### Cloud files are skipped (Windows)

The scan summary shows a non-zero `online-only` count, or videos you expect in a OneDrive (or
similar) folder are missing.

#### Cause

On Windows, rmedia skips files that are stored only online, because reading them would download
them.

#### Resolution

Make the files available offline in your cloud storage app (for example, **Always keep on this
device** in OneDrive), and then scan again.

> **Unverified:** The OneDrive menu wording is not from the rmedia source.

### "invalid pattern …"

```text
invalid pattern "<glob>": <reason>
```

An `--include` or `--exclude` pattern is not a valid glob. Check the brackets and braces in the
pattern, and quote it so that your shell does not change it.

### "skipping a path that cannot be listed one-per-line"

```text
warning: skipping a path that cannot be listed one-per-line: <path>
```

`rmedia scan --paths` found a file whose name contains a line break or is not valid UTF-8. That
name cannot be passed safely through `--inputs-from`, so it is left out. Rename the file, or pass it
to `rmedia clip` directly.

---

## Upscaling

These messages come from `rmedia upscale`, which is in development (0.2.0) and not in the
0.1.0 packages.

### "face model not found; using blurred background"

#### Cause

`--reframe smart` (the default) follows faces with the YuNet model, and rmedia could not find it.
It looks in the settings' `models_dir`, then `models/` next to the program, then
`<cache>/models`. Installers place the model; a development checkout gets it with
`cargo xtask fetch-models`.

#### Resolution

Put `face_detection_yunet_2026may.onnx` in one of those folders, or choose `--reframe blur` or
`--reframe center` to silence the warning.

### "smart reframe analysis failed (…); using the blurred background"

#### Cause

The face analysis could not run for this video (for example a damaged model file). The job still
finishes, over the blurred background.

#### Resolution

Check the model file (fetch it again), then re-run. Other videos are not affected.

### "smart reframe pans horizontally only; using a centre crop"

#### Cause

The video is taller than the target shape (for example 9:21 into 9:19.5). Smart reframe moves the
crop left and right only, so rmedia crops the centre.

#### Resolution

Nothing is wrong. Choose `--reframe blur` to keep the whole frame instead.

### "the gpu tier is not available on this machine" (or "the ai tier …")

#### Cause

You forced a tier this machine cannot run. The message ends with the reason, for example
`no Vulkan device`, `no usable hardware GPU (only software renderers)`, `the AI worker
(rmedia-sr) or its models are not installed`, or, for AI, the measured speed: `too slow on
Intel(R) Graphics (integrated): about 106 min for 60 s of 480p (limit 10 min)`. Nothing ran
(exit code 3).

#### Resolution

1. Run `rmedia doctor` and read the `tier:`, `gpu:` and `model:` lines.
2. If you installed or updated a GPU driver, run `rmedia doctor --recheck`.
3. The AI tier needs a graphics card fast enough for the self-test; integrated graphics usually
   are not. Use `--tier gpu`, `--tier cpu` or leave the default, `--tier auto`.

### `doctor` lists the same graphics card twice

#### Cause

Windows. The Vulkan loader reports one GPU as two devices, so `rmedia doctor` shows it at two
indexes with the same name and PCI ID. `vulkaninfo --summary` shows the same thing: two GPUs
with the same `deviceUUID`, which means one physical GPU. On the test laptop (Intel Iris Xe,
driver 101.7092) only one Vulkan driver was registered, so the likely cause is an implicit
Vulkan layer installed by other software, such as an overlay or capture tool (OBS, RivaTuner,
Steam) or the Vulkan SDK.

#### Resolution

Nothing is needed: both entries are the same GPU, and the GPU and AI tiers work as usual. To
find the layer, compare `vulkaninfo --summary` with and without implicit layers:

```powershell
$env:VK_LOADER_LAYERS_DISABLE = "~implicit~"; vulkaninfo --summary; Remove-Item Env:VK_LOADER_LAYERS_DISABLE
```

### "too slow: estimated N min for this clip on the AI tier"

#### Cause

You forced `--tier ai` and the self-test predicts the clip will take more than ten times its own
length. It still runs.

#### Resolution

Cancel with Ctrl-C if that is too long, and use the GPU tier, which is much faster.

### "the AI worker failed (GPU_RUNTIME): …"

#### Cause

The AI worker stopped during the job, usually because the graphics driver reset or ran out of
memory. The job failed (forced AI jobs never fall back); no partial file is left.

#### Resolution

1. Close other programs using the graphics card and try again.
2. Run `rmedia doctor --recheck`.
3. Use `--tier gpu` for this video.

### "GPU tier failed (…); retried on CPU"

#### Cause

An automatic GPU job failed (for example the GPU was undocked or the driver crashed), so rmedia
made the output on the CPU tier instead. The output is fine.

#### Resolution

Nothing is needed. Later automatic jobs use the CPU until the GPU is checked again. After fixing
the driver, run `rmedia doctor --recheck`.

### "unknown preset …"

#### Cause

The `--preset` name is not a built-in or user preset. The message lists the known names (exit
code 3).

#### Resolution

Run `rmedia upscale --list-presets`. If you added a preset file, check for
`warning: preset file … ignored`.

### "preset … cannot keep HDR; use --hdr sdr or an HDR-capable preset"

#### Cause

`--hdr keep` was used with a preset that is not HDR-capable, such as `reddit-916` (exit code 3).

#### Resolution

Use `--hdr sdr`, or a preset marked HDR-capable in `rmedia upscale --list-presets --json`
(`hdr_capable`).

### "the ffmpeg build lacks … needed for upscaling"

#### Cause

The video engine has no encoder (`libx265` for HEVC presets, `libx264` for H.264 presets) or
filter that upscaling needs (exit code 4).

#### Resolution

Run `rmedia doctor` and read the `encoder:` and `filters:` lines. Use the bundled engine, or an
FFmpeg build that has them. See [Video engine missing or too old](#video-engine-missing-or-too-old).

### "upscaled outputs are always .mp4"

#### Cause

You passed `--container` with something other than `mp4`.

#### Resolution

Nothing is wrong; the output is written as `.mp4`. Omit `--container`.

### Size, duration or free-space warnings

A warning such as `predicted size … exceeds the … limit` (preset limits, for example Reddit) or
`… has … free but these outputs need about …` does not stop the run. For the limit, shorten the
video, choose a lower `--crf` value, or use a preset without the limit. For free space, free up
disk space or choose another `-o` folder.

### Other upscale notices

These do not stop the run.

- `the source is SDR; it stays SDR`: you asked to keep HDR (`--hdr keep`), but the source has none.
  Nothing to fix.
- `GPU preview failed (…); using the CPU` (desktop app): the before/after preview could not use the
  GPU, so it was made on the CPU. The upscale itself still uses the tier you chose. If it keeps
  happening, run `rmedia doctor --recheck`.
- `could not store the capability record …` or `could not record the GPU failure in the capability
  record`: rmedia could not write `capability.json` in its state folder, so the next run checks
  the GPU again. Check that the state folder (see the configuration guide) is writable.

## Installation

### `rmedia` command not found

* **AppImage:** the command-line tool is inside the AppImage and is not on your `PATH`. Download the
  `rmedia-cli-<version>-<platform>` archive and unpack it.
* **Windows:** `rmedia.exe` is in the install folder (`%LOCALAPPDATA%\rmedia\` for the per-user
  setup). Add that folder to your `PATH`, or use the command-line archive.
* **Debian/Ubuntu:** the `.deb` puts `rmedia` in `/usr/bin`. Check that the package is installed.

### The desktop app does not start on Windows

#### Cause

The desktop app needs Microsoft WebView2. It comes with Windows 11 and current versions of
Windows 10. The setup program is expected to download it if it is missing.

#### Resolution

Install the Microsoft Edge WebView2 Runtime from Microsoft, and then start rmedia again. The
command-line tool does not need WebView2.

> **Unverified:** WebView2 download behaviour comes from the README and Tauri's installer defaults.
> Whether the `.msi` installs WebView2 was not checked. No rmedia error message for this case
> exists in the source.

### The AppImage shows rendering problems or does not start

> **Unverified:** The project research notes (`research/04-app-stack-and-packaging.md`) list known
> AppImage issues with GPU, Wayland and EGL rendering. No workaround is defined in the rmedia source.
> On Debian/Ubuntu, try the `.deb` package instead.

---

## GIF Export

These messages come from `rmedia gif`, `clip --gif`, `batch --gif` and the desktop GIF view,
which are in development (0.3.0).

### "the size budget cannot be reached …" (BUDGET_UNREACHABLE)

#### Cause

The range is too long or too busy for the size limit, even at the smallest width, frame rate and
colours the target allows. Nothing was written. The message says how many seconds fit. "the size
budget is below the smallest possible GIF" means the budget is too small for any GIF at all.

#### Resolution

Choose one:

1. Use a shorter range (`-s`/`-e`, or In and Out in the desktop app).
2. Add `--allow-trim` (desktop: **Allow trimming to fit**) to keep the part that fits.
3. Use `--format mp4` (desktop: **Reddit MP4**), which is usually five or more times smaller.
4. Raise the limit with `--hard-limit`, if the place you post allows it.

### "… is over the recommended … (within the … limit)" (OVER_RECOMMENDED)

#### Cause

The GIF is above the target's aim but below its limit. It was kept.

#### Resolution

Nothing is required. For a smaller file, lower `--width` or `--fps`, or use `--format mp4`.

### "gifski is not available (…); using the built-in engine" (ENGINE_FALLBACK)

#### Cause

The target (for example `max-quality`) or `--engine gifski` asked for gifski, or `--lossy` for
gifsicle ("--lossy needs gifsicle (…); ignored"), and rmedia could not find the program. The GIF
was made with the built-in engine.

#### Resolution

Run `rmedia doctor` to see where rmedia looked. Install the program, or point rmedia at it with
`--gifski`/`--gifsicle`, `RMEDIA_GIFSKI`/`RMEDIA_GIFSICLE`, or `gifski_path`/`gifsicle_path` in
`settings.json` (desktop: **Settings › GIF export › Choose gifski…**). Add
`--strict-engine` to make a missing engine an error (exit 4) instead.

### "15 fps is shown as 6–7 cs frame delays (≈ 15.0 fps)" (TIMING_APPROXIMATE)

#### Cause

GIF frame delays are whole hundredths of a second, so only 10, 20, 25 and 50 fps play exactly.
Other rates alternate delays and average out to the rate you chose.

#### Resolution

Nothing is wrong. Choose one of those rates to silence the note.

### "unknown GIF target … (known: …)" (TARGET_UNKNOWN)

#### Cause

The `--target` id is not a built-in or user target (exit code 3).

#### Resolution

Run `rmedia gif --list-targets`. If you added a target file in `<config>/gif-targets/`, check the
listed problems for it.

### "kept source width … (a GIF is never enlarged)"

#### Cause

The width you asked for is wider than the source, so rmedia kept the source width.

#### Resolution

Nothing is wrong: enlarging only makes a GIF bigger, not sharper. For an upright, enlarged video,
use `rmedia upscale` instead.

---

## Fit a Reddit Video

These messages come from `--fit` on `clip`, `upscale` and `batch`, manifests with `fit`, and the
desktop app's **Video target** (0.5.0). In the desktop app, the flag names read as the controls:
"allow trimming" for `--fit-allow-trim`, "the size limit" for `--fit-max-size`.

### "the range (…) is longer than … allows (…); use --fit-allow-trim to keep the first …" (RANGE_TOO_LONG)

#### Cause

The range is longer than the target's length limit (Reddit's is 15:00), or than the
`--fit-max-length` you set. Nothing was written (exit 3).

#### Resolution

Choose one:

1. Shorten the range.
2. Add `--fit-allow-trim` (desktop: **Allow trimming**) to keep the first part, up to the limit.

### "… s cannot fit … even at …x… (needs at least …); raise --fit-max-size or use --fit-allow-trim" (BUDGET_UNREACHABLE)

#### Cause

The size cap is too small for this length, even at the target's smallest picture size and audio
bitrate. The message gives the smallest cap that would work. Nothing was written (exit 3).

#### Resolution

Choose one:

1. Raise the cap (`--fit-max-size`, or **Maximum size**), up to the target's own.
2. Shorten the range.
3. Add `--fit-allow-trim` to keep the longest start that fits.

### "the output is still over its … cap after … encodes (last …)" (FIT_FAILED)

#### Cause

The encoder overshot the planned size and three lower retries did not bring it under the cap.
This is rare (very busy or noisy video at a very small cap). The over-size file was deleted, the
job failed (exit 1) and the other jobs ran.

#### Resolution

Lower the cap a little (for example 5% under the real limit) and run the job again, or shorten
the range. If it happens with a normal cap, report it with the `--json` output, whose
`detail.attempts` lists each encode's bitrate and size.

### "unknown video target "…" (known: …)" (TARGET_UNKNOWN)

#### Cause

No built-in or user video target has that id. A user file that could not be read is not
loaded.

#### Resolution

1. Run `rmedia clip --list-fit-targets` (desktop: **Settings › Targets**) to see the ids and any
   file problems.
2. Fix the file the warning names, or use one of the listed ids.

### "video target file … ignored: …"

#### Cause

A file in the `video-targets` folder is not valid JSON, misses a field, has a value out of range
(for example `max_bytes must be within 64 KiB and 4 GiB`), or repeats another file's id. The
other targets still work.

#### Resolution

Fix the file as the message says ([File Formats › Video target
files](../api/file-formats.md#video-target-files-video-targetsjson)), then check with
`rmedia doctor` or **Reload targets**.

### "--fit-max-size … is above …'s cap of …" and "--fit-max-length … is above …'s limit of …"

An override can only lower a target's limits (exit 2). For a larger cap or a longer limit, make
a user target with those values. "--fit-max-size needs --fit" means a `--fit-*` flag was given
without `--fit`, and "--fit cannot be combined with --gif" that both were.

## Building From Source

These messages come from the build tools, not from rmedia. The full steps are in the
[Development Guide](../developer/development-guide.md#desktop-app).

### "npm error could not determine executable to run" (`npx tauri dev`)

#### Cause

The desktop app's npm packages, including the Tauri CLI, are not installed in `apps/desktop`.
This happens on a fresh clone, or when `npx tauri` runs before `npm ci`.

#### Resolution

```bash
cd apps/desktop
npm ci
npx tauri dev
```

### "resource path `../../../binaries/rmedia-<triple>` doesn't exist"

The same message can name `rmedia-sr`, `rmedia-ffmpeg`, `rmedia-gifski` or another sidecar, or a
file in `models/`.

#### Cause

Tauri checks that every bundled program and resource exists, even for `tauri dev`. The engine
and GIF engines come from `cargo xtask fetch-tools`, `rmedia` and `rmedia-sr` from
`cargo xtask stage-cli`, and the models from `cargo xtask fetch-models`. These folders are not
in git, so a clone or a `git pull` doesn't create or update them.

#### Resolution

From the repository root:

```bash
cargo xtask fetch-tools
cargo xtask fetch-ncnn      # if third_party/ncnn/<triple> is missing (rmedia-sr needs it)
cargo xtask fetch-models
cargo xtask stage-cli
```

Then run `npx tauri dev` again from `apps/desktop`. After each `git pull`, run `fetch-tools` and
`stage-cli` again so the sidecars match the code.

---

## Still Stuck?

When you report a problem, include:

* the output of `rmedia doctor`;
* the full command and its output, run with `-v` (for example `rmedia -v clip …`);
* for the desktop app, the exact message text shown and the log file `logs/desktop.log` in the state
  folder (`~/.local/state/rmedia/` on Linux, `%LOCALAPPDATA%\OpenLogic\rmedia\data\` on Windows).
  It lists the paths of the videos you opened; remove any you do not want to share.

## Related Information

* [Getting Started](getting-started.md)
* [Desktop App Guide](desktop-guide.md)
* [Command-Line Guide](cli-guide.md)
* [CLI Reference](../api/cli-reference.md)
