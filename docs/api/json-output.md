# rmedia JSON Output Reference

This page documents the machine-readable output of `rmedia` with `--json` (FR-024, Principle II).
The shapes below were verified against the real binary (0.1.0, commit `bd1eef8`, bundled FFmpeg
n9.0.2) on generated test media. Long paths are shortened to `/work/...`, and `argv` arrays are
abbreviated where marked.

Code: `crates/rmedia-cli/src/render.rs`, `crates/rmedia-cli/src/commands/scan.rs`,
`crates/rmedia-core/src/{event.rs,error.rs,doctor.rs}`. Contract:
`specs/001-video-clipping/contracts/json-output.md`.

## Conventions

- Every top-level document has `"schema": 1` and a `"type"`.
- Times are seconds as JSON numbers with microsecond precision.
- Paths are strings. On Linux, bytes that are not valid UTF-8 are replaced with U+FFFD, so JSON
  output never fails on such names, but those names cannot be round-tripped.
- Key order is not significant. The CLI emits keys in alphabetical order, except the
  pretty-printed `doctor` document, which keeps field order (examples on this page are reordered
  for reading).
- With `--json`, stdout carries only JSON. Human-readable `error:` / `warning:` lines still go to
  stderr.

| Command | stdout |
|---|---|
| `doctor --json` | One pretty-printed document, `type: "doctor"` |
| `scan --json` | One document, `type: "scan"` |
| `clip`/`upscale`/`gif`/`batch --dry-run --json` | One document, `type: "plan"` |
| `clip`/`upscale`/`gif`/`batch --json` (run) | NDJSON: one event per line, ending with `type: "summary"` |
| `gif --list-targets --json` | One document, `type: "targets"` (0.3.0) |
| `clip --list-fit-targets --json` | One document, `type: "fit_targets"` (0.5.0) |
| `clip`, `batch` or `scan` failing before planning (engine missing, bad scan root, unreadable input) | One document, `type: "error"` (or `type: "plan"` with `issues` for clip list / manifest parse errors) |

## `doctor`

```json
{
  "schema": 1,
  "type": "doctor",
  "ffmpeg": { "path": "/work/binaries/rmedia-ffmpeg-x86_64-unknown-linux-gnu", "source": "config" },
  "ffprobe": { "path": "/work/binaries/rmedia-ffprobe-x86_64-unknown-linux-gnu", "source": "config" },
  "version": "n9.0.2-31-gc89d6ee1ca-20261021",
  "encoders": { "aac": true, "libopus": true, "libvpx-vp9": true, "libx264": true, "libx265": true },
  "filters": { "bwdif": true, "cas": true, "gblur": true, "hqdn3d": true, "libplacebo": true,
               "libvmaf": true, "scdet": true, "sendcmd": true, "tonemap": true, "zscale": true },
  "accurate_containers": ["mp4", "m4v", "mov", "mkv", "ts", "webm"],
  "ok": true,
  "problems": [],
  "tiers": {
    "cpu": { "available": true, "fps": 35.5 },
    "gpu": { "available": true, "device": 0, "fps": 21.4 },
    "ai": { "available": false, "reason": "the AI tier is not built yet" }
  },
  "gpus": [
    { "index": 0, "name": "Intel(R) Graphics (RPL-U)", "kind": "integrated", "device_id": "0xa721", "usable": true },
    { "index": 1, "name": "llvmpipe (LLVM 20.1.2, 256 bits)", "kind": "software", "device_id": "0x0", "usable": false, "reason": "software renderer" }
  ],
  "models": { "face_detection_yunet_2026may.onnx": "ok" },
  "capability": { "checked_at": "2026-10-19T05:51:14Z", "fingerprint": "affa6e4c…", "demoted": [] },
  "preset_problems": []
}
```

| Field | Type | Notes |
|---|---|---|
| `ffmpeg`, `ffprobe` | `{path, source}` or `null` | `source`: `config` (flag, settings or `RMEDIA_*` env var), `bundled`, `path` |
| `version` | string or `null` | First token after `ffmpeg version` |
| `encoders` | object | These five keys: `libx264`, `libx265`, `aac`, `libvpx-vp9`, `libopus`. Empty (`{}`) when the engine was not found. |
| `filters` | object | Ten filters that `rmedia upscale` uses: `zscale`, `cas`, `hqdn3d`, `bwdif`, `gblur`, `tonemap`, `sendcmd`, `scdet`, `libplacebo`, `libvmaf`, each `true` or `false`. Empty (`{}`) when the engine was not found. Added in 0.2.0. |
| `accurate_containers` | string[] | Containers whose video and audio encoders both exist |
| `ok` | boolean | `false` when the engine was not found or its encoders could not be read (exit 4). `doctor --json` reports a missing engine in this document (`ffmpeg`/`ffprobe`/`version` `null`), not as a `type: "error"` document. |
| `problems` | string[] | Human-readable problems |
| `tiers` | object, absent without the capability check | `cpu`, `gpu`, `ai`: `{available, reason?, device?, fps?}`. `fps` is the self-test throughput at the default preset size, encode included. Added in 0.2.0. |
| `gpus` | object[] | Vulkan devices: `index`, `name`, `kind` (`integrated`, `discrete`, `virtual`, `cpu`, `software`, `other`), `device_id`, `usable`, `reason` when not usable |
| `models` | object | Model file name → `ok` or `missing` |
| `capability` | object, absent without the check | `checked_at` (RFC 3339 UTC), `fingerprint`, `demoted[]` (`{tier, error, at}`: tiers that failed after an automatic choice) |
| `preset_problems` | string[] | User preset files that could not be used (`file: message`) |
| `fit` | object | Added in 0.5.0: `{"available": true, "targets": ["reddit-video", "sub-50mb"], "problems": [{file, message}]}`. `available` is `false`, with a `reason`, when `libx264` or `aac` is missing. `problems` lists the video target files that could not be used. It does not change `ok`. |
| `smart` | object | Added in 0.4.0: `{"available": true, "reason": null}`. `available` is `false` (with a `reason`) when the engine has no `libx264`; smart jobs then fall back to accurate mode. It does not change `ok`. |
| `gif` | object | Added in 0.3.0: `gif` and `mp4` (booleans: the built-in GIF engine and the Reddit MP4 can run), `missing` (filters, muxers or encoders either lacks), `engines` (`[{name, path, source, version, ok, reason}]` for gifsicle and gifski) and `target_problems` (user GIF target files that could not be used). None of it changes `ok`. |

## `scan`

Real output (two videos and one fake `.mp4`):

```json
{"schema":1,"type":"scan",
 "roots":["/work/v"],
 "videos":[
  {"path":"/work/v/a.mp4","size":3230114,"duration":30.0,"width":640,"height":360,"fps":25.0,
   "video_codec":"h264","container":"mp4","audio_streams":1,"subtitle_streams":0},
  {"path":"/work/v/sub/b.mkv","size":735368,"duration":20.0,"width":320,"height":240,"fps":25.0,
   "video_codec":"h264","container":"mkv","audio_streams":0,"subtitle_streams":0}],
 "rejected":[{"path":"/work/v/fake.mp4","reason":"unreadable"}],
 "skipped":{"hidden":0,"temp":0,"symlink":0,"excluded":0,"cloud":0},
 "elapsed_ms":31}
```

| Field | Notes |
|---|---|
| `videos[].duration`, `width`, `height`, `fps`, `video_codec` | `null` when unknown. `fps` is rounded to 3 decimals. |
| `videos[].container` | Lower-case file extension, not the detected format |
| `rejected[].reason` | `unreadable` (ffprobe failed), `no_video_stream` (audio or cover art only), `image` (still image with a video extension), `inaccessible` (permission error, symlink loop, or replaced by a symlink during the scan) |
| `skipped.cloud` | Online-only cloud files (Windows); always 0 elsewhere |

The CLI document omits the rejection `detail` text; use `-v` without `--json` to see it.

## Plan (`--dry-run --json`, and plan errors)

Real dry run (one fast clip, `argv` shown in full):

```json
{"schema":1,"type":"plan","run_id":"0dde93ad7775daac",
 "jobs":[{"id":1,"source":"/work/v/a.mp4",
   "output":"/work/v/clips/a_001_00-00-10.500_00-00-15.500.mp4",
   "status":"planned","mode":"fast",
   "requested":{"start":10.5,"end":15.5},"predicted":{"start":10.0,"end":15.5},
   "warnings":[],
   "argv":["-hide_banner","-nostdin","-n","-loglevel","warning","-progress","pipe:1","-nostats",
           "-stats_period","0.25","-ss","10.500000","-protocol_whitelist","file,pipe",
           "-i","file:/work/v/a.mp4","-t","5.000000","-map","0:0","-map","0:1",
           "-map_metadata","0","-map_chapters","-1","-c","copy","-avoid_negative_ts","make_zero",
           "-movflags","+faststart","-f","mp4",
           "file:/work/v/clips/.a_001_00-00-10.500_00-00-15.500.rmedia-0dde93ad7775daac-1.part"]}],
 "issues":[],
 "summary":{"planned":1,"skipped":0,"errors":0}}
```

### `jobs[]`

| Field | Type | Notes |
|---|---|---|
| `id` | integer | 1-based, stable within the plan |
| `source`, `output` | string | Absolute paths |
| `status` | `"planned"` \| `"skip"` | `skip` adds `skip_reason` (for example `"output already exists"`) |
| `mode` | `"fast"` \| `"accurate"` \| `"smart"` | The mode the job will run in: a smart job that falls back while planning says `accurate` |
| `requested` | `{start, end}` | `end` is resolved: an end past the video, or `end`, becomes the duration |
| `predicted` | `{start, end}` | Fast mode only: the keyframe the clip will start on |
| `warnings` | string[] | For example `end 00:00:40.000 is past the end of the video; clip ends at 00:00:30.000`, `accurate mode cannot write .avi; writing .mp4 instead (choose --container to override)` |
| `argv` | string[] | The exact ffmpeg arguments, excluding the program; the last item is the temp file |
| `kind` | `"upscale"` | Upscale jobs only (0.2.0). Clip jobs have no `kind` key and keep the shape above |
| `upscale` | object | Upscale jobs only; see [Upscale jobs](#upscale-jobs) |
| `cwd` | string | Upscale jobs and smart clip jobs: the job's scratch folder. Upscale jobs omit `mode` and `predicted` |
| `smart` | object | Clip jobs that asked for smart mode (0.4.0); see [Smart cut](#smart-cut) |
| `pipeline` | string[][] | Smart clip jobs (0.4.0): the five argvs, head, copy, tail, audio and join (no audio step without audio). AI-tier upscale jobs: the three argvs of the pipeline, in order: ffmpeg #1 (decode and frame, raw RGB to stdout), `rmedia-sr` (the AI worker), ffmpeg #2 (raw frames on stdin, compose and encode). `argv` is the third |
| `origin` | object | Where the clip came from (0.6.0, every job); see [Cut lists](#cut-lists) |
| `written`, `frames` | `{start, end}` | Cut-list and timecode jobs (0.6.0), when a start or end was written as timecode or a frame number |
| `transition` | `{kind, frames}` or `null` | EDL jobs (0.6.0); see [Cut lists](#cut-lists) |

### Upscale jobs

Added in 0.2.0. An upscale job has the clip job fields (minus `mode` and `predicted`) plus
`kind`, `cwd` and an `upscale` block. `requested` is the span being processed: 0 to the end of
the video. Real dry run, abridged (`argv` omitted):

```json
{"id":1,"kind":"upscale","source":"/work/t.mp4","output":"/work/upscaled/t_phone-fill.mp4",
 "status":"planned","requested":{"start":0.0,"end":2.0},
 "warnings":[],
 "cwd":"/work/upscaled/.t_phone-fill.rmedia-c06fbb266d959734-1.d",
 "upscale":{"preset":"phone-fill","size":[1080,2340],"reframe":"smart","reframe_applied":"blur",
   "motion":"normal","tier":"cpu","tier_reason":"auto: the classical CPU tier","suggest":null,
   "hdr":"sdr","no_upscale_needed":false,"estimate":{"bytes":1137240,"secs":1.5},
   "limit_warnings":[],"reframe_analysis":{"status":"ready","cache":"miss","crop":[332,720],
   "axis":"x","fps":30.0,"shots":[{"start":0.0,"end":6.0,"kind":"tracked"},
   {"start":6.0,"end":10.0,"kind":"tracked"}],"fallback_ranges":[],
   "path":{"hz":10,"keyframes":[[0.0,0],[0.1,0],["…"]]}}}}
```

| `upscale` field | Notes |
|---|---|
| `preset`, `size` | Preset id and output `[width, height]` |
| `reframe` | What was requested: `smart`, `center` or `blur` |
| `reframe_applied` | What is used. `smart` becomes `blur` without a face model, when the analysis fails, or when no face fits anywhere in the video; `center` when the video is taller than the target |
| `motion` | `calm`, `normal` or `fast` |
| `tier`, `tier_reason` | `cpu`, `gpu` or `ai`, and why: for example `auto: Intel(R) Graphics (RPL-U) passed the self-test`, `auto: … measured slower than the CPU here (21 vs 35 fps); the CPU tier`, `auto: no Vulkan device; the classical CPU tier`, `forced: gpu`, `forced: ai` |
| `suggest` | `"ai"` when the AI tier is available, was not chosen, and the source is under 720p; otherwise `null`. `auto` never picks AI itself |
| `hdr` | `sdr` or `keep` |
| `no_upscale_needed` | The source is already at or above the target size |
| `estimate` | `{bytes, secs}`: rough output size and processing time |
| `limit_warnings` | Platform limit messages (also `LIMIT_EXCEEDED` issues) |
| `reframe_analysis` | `status`: `not_needed` (centre, blur, matching aspect), `pending` (`--no-analyze`) or `ready`. When ready: `cache` (`hit`/`miss`), `crop` `[w,h]`, `axis` `x`, `fps`, `shots` (`start`, `end`, `kind`: `tracked`, `fallback` or `mixed`), `fallback_ranges` (blurred-background ranges), and `path` `{hz:10, keyframes:[[seconds, x], …]}`. Times are source seconds |

### GIF jobs

Added in 0.3.0. A GIF job (`kind: "gif"`, from `rmedia gif`, `clip --gif`, `batch --gif`) has the
clip job fields plus `notices` (coded warnings; every message is also in `warnings`), `pipeline`
(the argv of every process, in order) and a `gif` block. Real dry run with `--budget 1MB`,
abridged (`argv`, `pipeline` omitted):

```json
{"id":1,"kind":"gif","status":"planned","requested":{"start":0.0,"end":6.0},
 "notices":[{"code":"TIMING_APPROXIMATE","message":"15 fps is shown as 6–7 cs frame delays (≈ 15.0 fps)"}],
 "gif":{"target":"reddit-post","target_verified":true,"format":"gif","engine":"builtin",
   "engine_reason":"target engine: builtin","optimiser":"gifsicle 1.98","loop":"forever",
   "budget":{"soft":1000000,"hard":1000000},"floors":{"width":320,"fps":10},"allow_trim":false,
   "settings":{"width":720,"height":405,"fps":15.0,"timing":{"exact":false,"avg_cs":6.67},
     "colours":256,"dither":{"bayer":4},"lossy":10},
   "estimate":{"bytes":776911,"from":"search","mp4_bytes":495728,
     "lowered":[{"setting":"lossy","from":10,"to":70},{"setting":"dither","from":{"bayer":4},"to":{"bayer":5}},
                {"setting":"colours","from":256,"to":128},{"setting":"fps","from":15.0,"to":10.0},
                {"setting":"width","from":720,"to":554}],
     "settings":{"width":554,"height":312,"fps":10.0,"…":"…"}},
   "notes":[]}}
```

| `gif` field | Notes |
|---|---|
| `target`, `target_verified` | The target id; `false` while Reddit's limits are unverified |
| `format` | `gif` or `mp4` |
| `engine`, `engine_reason` | `builtin`, `gifski` or `libx264` (MP4), and why |
| `optimiser` | `"gifsicle 1.98"`, or `null` when no post-pass runs |
| `budget`, `floors` | `{soft, hard}` bytes or `null` (no search); the lowest width and fps the search may use |
| `settings` | The starting settings: `width`, `height`, `fps`, `timing` (`exact`, `avg_cs` centiseconds per frame), `colours`, `dither`, `lossy`; `gifski` (`{quality, lossy_quality?…}`) for gifski jobs, `crf` for MP4 jobs |
| `estimate` | `from`: `search` (the budget search's prediction), `sample` (one sample, no budget) or `pending` (not sampled: `--no-sample`, `batch`). `bytes`, `lowered` (in ladder order), the predicted `settings`, and `mp4_bytes` (the "MP4 would be smaller" hint, targets with it) |
| `notes` | Plain notes ("kept source width 1080", "--colors is ignored by gifski") |

### Smart cut

Added in 0.4.0. Every field is additive: a job that did not ask for smart mode has no `smart`
key, and a plan with no such job has no `smart` totals. A smart clip job has `cwd` (its scratch
folder; the join step reads `list.txt` from it), `pipeline` (head, copy, tail, audio and join, in
order; `argv` is the join) and a `smart` block. Real dry run, abridged (`argv` and `pipeline`
omitted):

```json
{"id":1,"source":"/work/src.mp4","output":"/work/clips/src_001_00-00-03.320_00-00-20.720.mp4",
 "status":"planned","mode":"smart","requested":{"start":3.32,"end":20.72},"warnings":[],
 "cwd":"/work/clips/.src_001_00-00-03.320_00-00-20.720.rmedia-6ba646246d79a2b7-1.d",
 "smart":{"requested":true,"mode":"smart","strict":false,
   "head":{"span":{"start":3.32,"end":4.0},"frames":17},
   "copy":{"span":{"start":4.0,"end":20.0},"frames":400},
   "tail":{"span":{"start":20.0,"end":20.72},"frames":18},
   "copied_share":0.9195,"fallback":null}}
```

A fallback found while planning: the job runs as `accurate`, has no `cwd` or `pipeline`, and
carries the reason as a warning, a `SMART_FALLBACK` notice and `smart.fallback`:

```json
{"id":1,"mode":"accurate","…":"…",
 "warnings":["smart cut not possible: the video has open GOPs (frames that depend on the previous GOP); cutting in accurate mode"],
 "notices":[{"code":"SMART_FALLBACK","detail":{"reason":"open_gop"},
   "message":"smart cut not possible: the video has open GOPs (frames that depend on the previous GOP); cutting in accurate mode"}],
 "smart":{"requested":true,"mode":"accurate","strict":false,"head":null,"copy":null,"tail":null,
   "copied_share":null,"fallback":"open_gop"}}
```

| `smart` field | Notes |
|---|---|
| `requested` | Always `true` (the block is present only when smart was asked for) |
| `mode` | `smart`, or `accurate` after a fallback |
| `strict` | `true` with `--no-smart-fallback` or `smart_fallback: false` |
| `head`, `tail` | `{span, frames}` re-encoded at each end, or `null` when the range starts or ends on a keyframe |
| `copy` | `{span, frames}` stream-copied, or `null` after a fallback |
| `copied_share` | Copied frames over all frames, 4 decimals; `null` after a fallback |
| `fallback` | `null`, or one of `encoder_missing`, `codec`, `container`, `profile`, `pixel_format`, `interlaced`, `vfr`, `rotation`, `no_full_gop`, `open_gop`, `params_changed`, `seam_check` ([what each means](../user/troubleshooting.md#smart-cut-not-possible-reason-cutting-in-accurate-mode)) |

The plan document gains `"smart":{"smart":2,"fallback":{"open_gop":1},"not_applied":0}`:
`smart` counts the jobs that will be smart-cut, `fallback` the jobs that will run in accurate
mode, by reason, and `not_applied` the smart jobs that upscale or make a GIF (they are
re-encoded anyway; `SMART_NOT_APPLIED` notice). `unreadable` (absent when 0) counts jobs cut in
accurate mode because their keyframes could not be read, which have no reason code; their dry-run
line reads `smart → accurate: the keyframes could not be read`.

With `--no-smart-fallback`, a reason found while planning is an error issue and nothing runs
(exit 3):

```json
{"severity":"error","code":"SMART_UNAVAILABLE","detail":{"reason":"open_gop"},
 "message":"smart cut not possible: the video has open GOPs (frames that depend on the previous GOP)"}
```

### Fit

Added in 0.5.0 (feature 005). Every field is additive: a job without `--fit` (or a manifest
`fit`) has no `fit` key. A fit job is a clip or upscale job with a `fit` block, a `pipeline`
(every encode pass in order; `argv` is the one that writes the output) and a `cwd` (its scratch
folder, which holds the two-pass log). Real dry run, abridged (`argv` and `pipeline` omitted):

```json
{"id":1,"source":"/work/talk.mp4","output":"/work/clips/talk_001_00-00-00.000_00-00-25.000.mp4",
 "status":"planned","mode":"accurate","requested":{"start":0.0,"end":25.0},
 "warnings":["size lowered 1920x1080 → 1440x810 to fit reddit-video"],
 "notices":[{"code":"FIT_LOWERED","message":"size lowered 1920x1080 → 1440x810 to fit reddit-video"}],
 "cwd":"/work/clips/.talk_001_00-00-00.000_00-00-25.000.rmedia-91deed3094f2fff2-1.d",
 "fit":{"target":"reddit-video","target_verified":true,"cap":5000000,"max_length":900.0,
   "len":25.0,"trimmed_from":null,"mode":"budget","size":[1440,810],"fps":30.0,
   "video_kbps":1440,"crf":null,"audio_kbps":128,"predicted_bytes":4900000,
   "lowered":[{"setting":"size","from":[1920,1080],"to":[1440,810]}],"passes":2}}
```

| `fit` field | Notes |
|---|---|
| `target`, `target_verified` | The video target's id, and whether its limits are confirmed |
| `cap`, `max_length` | The size cap in bytes and the length limit in seconds, after any override |
| `len`, `trimmed_from` | The output's length in seconds; the requested length when the range was trimmed, else `null` |
| `mode` | `budget` (two passes at `video_kbps`, `crf` `null`) or `quality` (one pass at `crf`, with `video_kbps` as the ceiling) |
| `size`, `fps` | The output's `[width, height]` and frame rate (3 decimals) |
| `video_kbps`, `audio_kbps` | kbit/s; `audio_kbps` is `null` when the output has no audio |
| `predicted_bytes` | The planned size; in quality mode an upper bound |
| `lowered` | `[{setting, from, to}]`: `size` (`[w, h]`) or `audio_kbps` |
| `passes` | 2 in budget mode, 1 in quality mode |

A refusal is an error issue and nothing runs (exit 3): `RANGE_TOO_LONG` (`detail.len`,
`detail.max_length`), `BUDGET_UNREACHABLE` (`detail.min_cap`) or `TARGET_UNKNOWN`. The desktop
app's `fit_plan` returns the same block ([Desktop IPC](desktop-ipc.md)).

`clip --list-fit-targets --json` prints one document, `type: "fit_targets"`: `targets` (each
target's fields from its file, plus `source`, `builtin` or `user`, and `file` for user targets)
and `problems` (`[{file, message}]`, the files that could not be used):

```json
{"schema":1,"type":"fit_targets","targets":[{"id":"reddit-video","name":"Reddit video post",
  "verified":true,"max_bytes":1073741824,"max_duration":900.0,"long_side":1920,"…":"…",
  "source":"builtin"}],
 "problems":[{"file":"/home/me/.config/rmedia/video-targets/broken.json",
   "message":"EOF while parsing an object at line 2 column 0"}]}
```

### Cut Lists

Added in 0.6.0 (feature 006). The keys are only added: `"schema": 1` stays, and a plan of 0.5.0
inputs differs only by `origin`.

Every job has an `origin`, a `kind` tag plus its fields:

| `kind` | Fields |
|---|---|
| `cli` | none |
| `gui` | none |
| `line` | `file`, `line` |
| `json_path` | `file`, `path` |
| `chapter` | `number` (1-based), `title` (or absent) |
| `edl_event` | `file`, `line`, `event`, `reel`, `clip_name` (or absent) |
| `list_line` | `file`, `line`, `list_kind` |

`list_kind` is one of `clips`, `youtube`, `losslesscut`, `losslesscut-frames`. When a start or end
was written as timecode or a frame number, the job also has:

| Key | Shape | Notes |
|---|---|---|
| `written` | `{start, end}` | The text as written, or `null` for a side written as a clock time |
| `frames` | `{start, end}` | 0-based frame numbers, or `null` |
| `transition` | `{kind, frames}` | EDL dissolves (`D`) and wipes (`W`) only: `kind` is `dissolve` or `wipe`. The clip is the incoming side, cut without the effect |

`requested` always holds the exact times. Titles and names have control characters removed.

Real dry run of the EDL in [File Formats › CMX3600 EDL](file-formats.md#cmx3600-edl) (paths
shortened, the first job only, `argv` left out):

```json
{"schema":1,"type":"plan","run_id":"baca8da248e355fa",
 "jobs":[{"id":1,"source":"/work/plain.mp4","output":"/work/clips/plain_001_plain.mp4",
   "status":"planned","mode":"accurate","requested":{"start":4.2,"end":4.56},
   "origin":{"kind":"edl_event","file":"/work/cuts.edl","line":3,"event":1,"reel":"AX",
             "clip_name":"plain.mp4"},
   "written":{"start":"00:00:04:05","end":"00:00:04:14"},
   "frames":{"start":105,"end":114},
   "warnings":[]}],
 "cut_lists":[{"source":"/work/plain.mp4","kind":"edl","file":"/work/cuts.edl","title":"test",
   "fcm":"non_drop","frame_rate":"25/1","vfr":false,"clips":2,
   "skipped":[{"code":"EDL_TRANSITION_OUTGOING",
               "message":"the outgoing side of a dissolve or wipe has no length",
               "origin":{"kind":"edl_event","file":"/work/cuts.edl","line":5,"event":2,
                         "reel":"AX","clip_name":"plain.mp4"}},
              {"code":"EDL_AUDIO_ONLY","message":"audio only",
               "origin":{"kind":"edl_event","file":"/work/cuts.edl","line":9,"event":3,"reel":"AX"}}]}],
 "issues":[],
 "summary":{"planned":2,"skipped":0,"errors":0}}
```

`cut_lists` has one entry per cut-list source in the plan (a video's chapters, or a list file),
in source order. It is absent when the plan has none, so `-s/-e` and plain clip lists without
timecode keep the 0.5.0 shape.

| Field | Notes |
|---|---|
| `source` | The video |
| `kind` | `chapters`, `clips`, `youtube`, `edl`, `losslesscut` or `losslesscut-frames` |
| `file` | The list file (absent for `chapters`) |
| `title`, `fcm`, `start_timecode` | EDL only, when present. `fcm` is `non_drop` or `drop` |
| `frame_rate`, `vfr` | The rate timecode and frame numbers count at (`"30000/1001"`), and whether the video has a variable frame rate |
| `clips` | Jobs planned from this source, including ones `on_exists: skip` will skip |
| `skipped` | Entries that give no job by design, each `{code, message, origin}` |
| `notes` | Facts worth knowing, for example `2 tag columns ignored` |

Skip codes:

| Code | When |
|---|---|
| `EMPTY_CHAPTER` | A chapter or entry with no length |
| `NOT_SELECTED` | A chapter left out by `--chapters-select` or `--chapters-title` (JSON and `-v` only) |
| `EDL_AUDIO_ONLY` | An EDL event on audio tracks only |
| `EDL_OTHER_SOURCE` | An EDL event for another clip or reel than this video's |
| `EDL_TRANSITION_OUTGOING` | The zero-length outgoing line of a dissolve or wipe |
| `EDL_ZERO_LENGTH` | Any other EDL event whose source in equals its source out |
| `EDL_KEY` | A key event (`K`, `KB`, `KO`) |
| `EDL_SPEED_CHANGE` | An event with an `M2` speed change |
| `EDL_GENERATOR` | Black or bars (`BL`, `BLACK`, `BARS`) |

An entry that fails while planning (for example, one past the end of the video) is not a skip:
it is an `issues[]` error. Parse errors are `INVALID_INPUT` issues with the file and line.

### `issues[]` and Errors

When any issue has severity `error`, nothing runs (exit 3, or 4 when every error is
`ENGINE_MISSING`). The plan document goes to stdout and each issue also goes to stderr.

```json
{"schema":1,"type":"plan","run_id":"","jobs":[],
 "issues":[
  {"severity":"error","code":"INVALID_INPUT","file":"/work/bad.txt","line":3,
   "message":"missing end after \"0:05\" (use END, +DURATION or end)"},
  {"severity":"error","code":"INVALID_INPUT","file":"/work/bad.txt","line":4,
   "message":"invalid time \"1:7x\": expected seconds, [HH:]MM:SS[.mmm] or 1h2m3s"}],
 "summary":{"planned":0,"skipped":0,"errors":2}}
```

| Field | Notes |
|---|---|
| `severity` | `error` \| `warning` |
| `code` | Error code (see [Error codes](#error-codes)) |
| `file` + `line` | Clip lists, CSV manifests, JSON syntax errors |
| `file` + `json_path` | JSON manifest semantic errors, for example `videos[0].clips[1]` |
| `origin` | Cut-list issues (0.6.0): the origin flattened: `file`, `line`, `event`, `reel`, `clip_name` for an EDL event, `chapter` and `title` for a chapter, `list_kind` for a list line |
| `detail` | Structured facts, when the code has them: `SMART_UNAVAILABLE` has `{reason}` (0.4.0) |
| (no location) | Requests from the command line, for example `end (00:00:10.000) is not after start (00:00:20.000)` or `source not found: /work/v/nope.mp4` (`SOURCE_MISSING`) |

`run_id` is `""` when parsing failed before planning.

### `type: "error"`

Used for failures that are neither parse nor plan issues. Real example:

```json
{"schema":1,"type":"error","code":"ENGINE_MISSING","message":"/nonexistent does not exist"}
```

Codes used here: `ENGINE_MISSING` (exit 4) and `INVALID_INPUT` (exit 3).

## Run Events (NDJSON)

`clip`/`batch --json` without `--dry-run` streams one JSON object per line. Real run:

```text
{"schema":1,"type":"run_started","run_id":"d0ff2aee7763899e","total_jobs":1,"total_media":5.0}
{"schema":1,"type":"job_started","job_id":1}
{"schema":1,"type":"job_progress","job_id":1,"fraction":1.0,"out_time":5.08059,"speed":2390.0,"eta_ms":0}
{"schema":1,"type":"run_progress","done":0,"total":1,"fraction":1.0}
{"schema":1,"type":"job_finished","job_id":1,"outcome":{"status":"succeeded","output":"/work/v/clips/a_001_00-00-10.500_00-00-15.500.mp4","actual":{"start":10.0,"end":15.6},"adjusted":true}}
{"schema":1,"type":"run_progress","done":1,"total":1,"fraction":1.0}
{"schema":1,"type":"summary","succeeded":1,"skipped":0,"failed":0,"cancelled":0,"exit_code":0,"jobs":[{"id":1,"source":"/work/v/a.mp4","output":"/work/v/clips/a_001_00-00-10.500_00-00-15.500.mp4","requested":{"start":10.5,"end":15.5},"status":"succeeded","actual":{"start":10.0,"end":15.6},"adjusted":true}]}
```

| `type` | Fields | Notes |
|---|---|---|
| `run_started` | `run_id`, `total_jobs`, `total_media` | `total_media`: seconds of media to produce (jobs that will run) |
| `job_started` | `job_id` | |
| `job_progress` | `job_id`, `fraction` (0–1), `out_time`, `speed`?, `eta_ms`? | At most about 10 per second per job; the final block is always sent |
| `job_warning` | `job_id`, `message`, `code`? | One per plan warning, at job start, and for warnings found while the job runs. `code` only for coded warnings (0.3.0: `OVER_RECOMMENDED`, `ENGINE_FALLBACK`, `TIMING_APPROXIMATE`, `LONG_RANGE`, `DISK_FULL`; 0.5.0: `FIT_LOWERED`, `FIT_TRIMMED`; 0.4.0: `SMART_FALLBACK`, with `detail.reason`, also when a seam check or a parameter change turns a running smart job into an accurate one) |
| `job_stage` | `job_id`, `stage`, `index`, `of` | Upscale jobs (0.2.0) and GIF jobs (0.3.0). Names the stage the job entered, for example `render` (1 of 2) then `verify` (2 of 2). GIF stages, in order and only those that apply: `analyze` (smart framing), `search` (with a budget), `palette`, `encode`, `optimise` (gifsicle), `verify`. `job_progress.fraction` covers the whole job, weighted across stages. Smart clip jobs (0.4.0): `head`, `copy`, `tail`, `audio`, `join`, `verify` (only those that apply); after a run-time fallback the job enters `accurate`, which takes the rest of the progress bar, and is redone in accurate mode. Fit jobs (0.5.0): `pass1`, `pass2`, `verify` in budget mode (a retry enters `pass2` again), `encode`, `verify` in quality mode; a fit upscale has these instead of `render`. Other clip jobs emit none. |
| `job_finished` | `job_id`, `outcome` | See below. Skipped jobs emit only this event. |
| `run_progress` | `done`, `total`, `fraction`, `eta_ms`? | Weighted by media length. Throttled to about 4 per second, plus one after each finished job. `eta_ms` only when 2% < fraction < 100%. |
| `summary` | `succeeded`, `skipped`, `failed`, `cancelled`, `exit_code`, `jobs[]` | **Always the last line**, also on cancel; a cancel before the run starts gives one with no jobs and `exit_code` 130 (0.3.0). This is the core's `run_finished` event, renamed by the CLI. |

### `outcome` (in `job_finished`, flattened into `summary.jobs[]`)

| `status` | Extra fields |
|---|---|
| `succeeded` | `output` (path actually written; may differ under `rename`) and `measure` (`clip` or `upscale`, added in 0.2.0; `gif`, added in 0.3.0), plus the fields for that measure below |
| `skipped` | `reason`: `output already exists`, or `output appeared while the clip was being made` |
| `failed` | `error` `{code, message, stderr_tail?, detail?}` (`detail` only for `BUDGET_UNREACHABLE`, 0.3.0, `SMART_UNAVAILABLE`, `{reason}`, 0.4.0, and `FIT_FAILED`, `{cap, attempts}`, 0.5.0) |
| `cancelled` | — |

`summary.jobs[]` items have `id`, `source`, `output`, `requested`, plus the outcome fields.

**`measure: "clip"`** adds `actual` `{start,end}` and `adjusted` (true when start or end differ
from the request by more than 50 ms). These two keys are unchanged from 0.1.0. A job that asked
for smart mode (0.4.0) also has `smart`:

```json
{"status":"succeeded","measure":"clip","actual":{"start":3.32,"end":20.72},"adjusted":false,
 "smart":{"mode_used":"smart","copied_frames":400,"reencoded_frames":35,"copied_share":0.9195,
          "fallback":null}}
```

After a fallback: `"mode_used":"accurate","copied_frames":0,"reencoded_frames":<all>,
"copied_share":0.0` and `fallback` set to the reason.

A fit job (0.5.0), clip or upscale, also has `fit`. Real outcome of a trimmed fit:

```json
{"status":"succeeded","measure":"clip","actual":{"start":0.0,"end":10.0},"adjusted":false,
 "fit":{"bytes":8545351,"cap":50000000,"mode":"quality","video_kbps":7465,"audio_kbps":128,
        "attempts":[{"video_kbps":7465,"bytes":8545351}],"trimmed":true,"size":[1920,1080],
        "fps":30.0}}
```

`bytes` is the committed file's size, always at most `cap`. `attempts` lists every encode of
the output (more than one after a retry; the last is the file). A job still over the cap after
3 retries fails with `FIT_FAILED` (`detail.cap`, `detail.attempts`) and writes nothing.

**`measure: "gif"`** (0.3.0) adds `span`, `format`, `bytes`, `width`, `height`, `fps`, `timing`,
`colours`, `dither` and `lossy` (built-in engine only; otherwise the keys are absent), `engine`, `optimiser` (bool:
true when gifsicle's file is the output; false when it did not run, or when its file was not smaller and the plain GIF was
kept, and then `lossy` is absent too), `loop`, `deterministic`, `trimmed` (`{start,end}` when `--allow-trim` shortened the range, else
`null`), `mp4_estimate`, and `search` (`null` without a budget):

```json
{"status":"succeeded","measure":"gif","format":"gif","bytes":783579,"width":554,"height":312,
 "fps":10.0,"timing":{"avg_cs":10.0,"exact":true},"colours":128,"dither":{"bayer":5},"lossy":90,
 "engine":"builtin","optimiser":true,"loop":"forever","deterministic":true,"trimmed":null,
 "mp4_estimate":495728,
 "search":{"encodes":8,"fit":"soft","lowered":["…"],
   "steps":[{"n":1,"kind":"sample","bytes":1101900,"estimate":2176205,"settings":{"…":"…"}},"…"]}}
```

`search.fit` is `soft` (within the aim) or `hard` (over the aim, within the limit:
`OVER_RECOMMENDED`). `steps[].kind` is `sample`, `post` (a gifsicle re-run, not an encode) or
`full`; `encodes` counts samples and full encodes (at most 9).

**`measure: "upscale"`** adds:

| Field | Notes |
|---|---|
| `span` | `{start,end}` of the output |
| `tier_used` | `cpu` or `gpu` (`ai` later) |
| `tier_fallback` | `true` when an automatic GPU job failed and was retried once on the CPU tier (a `job_warning` says so) |
| `fallback_ranges` | `{start,end}` ranges that used the blurred background instead of smart reframe |
| `no_upscale_needed` | The source was already at or above the target size |

Real upscale outcome:

```json
{"status":"succeeded","output":"/work/out/t_phone-fill.mp4","measure":"upscale",
 "span":{"start":0.0,"end":2.0},"tier_used":"cpu","tier_fallback":false,
 "fallback_ranges":[],"no_upscale_needed":false}
```

## `rmedia upscale --list-presets --json`

Added in 0.2.0. One document:

```json
{"schema":1,"type":"presets","default":"phone-fill",
 "presets":[{"id":"phone-fill","name":"Phone fill","size":[1080,2340],"devices":["…"],
             "codec":"hevc","max_fps":60,"hdr_capable":true,"limits":null,"source":"builtin"}],
 "problems":[{"file":"/home/me/.config/rmedia/presets/bad.json","message":"…"}]}
```

`source` is `builtin` or the path of the user preset file. `problems` lists user preset files that
were ignored. `limits` is `null` or an object with `max_bytes` and `max_duration`, as in the
Reddit presets. The `devices` array in the example is abridged.

In fast mode `actual.start` is the predicted keyframe and `actual.end` = start + measured output
duration. In the example above, the request was 10.5–15.5 and the clip was produced as
10.0–15.6.

## Error Codes

Stable codes from `Error::code()` (`crates/rmedia-core/src/error.rs`) plus `INTERNAL`
(`exec/mod.rs`):

| Code | Where it appears | Meaning |
|---|---|---|
| `INVALID_INPUT` | Issues, `error` documents | Malformed time, clip list, manifest, template or container; end not after start; output would overwrite a source; output collision; no keyframe found |
| `SOURCE_MISSING` | Issues | Source file does not exist |
| `PROBE_FAILED` | Issues | ffprobe could not read the source, or it has no video stream |
| `OUTPUT_EXISTS` | Internal | Surfaced as a `skipped` outcome, not as a failure |
| `OUTPUT_UNWRITABLE` | `failed` outcome | Output folder cannot be created, permission denied, read-only file system, fsync/commit failure |
| `DISK_FULL` | `failed` outcome; plan and `job_warning` warnings | ffmpeg reported no space left, or a GIF or Reddit MP4 reached the output folder's free space (it is stopped first, less a 64 MiB reserve). As a warning: an output folder looks too small for the estimated outputs (at plan time; for a GIF also after sampling, from the sampled size; a smart clip counts about twice its size, for its parts and the joined file) |
| `ENGINE_FAILED` | `failed` outcome | ffmpeg exited with an error. The message is the most specific stderr line; `stderr_tail` holds up to 50 lines. |
| `ENGINE_MISSING` | Issues, `error` documents | Engine not found, too old, or encoder missing for accurate mode |
| `VERIFY_FAILED` | `failed` outcome | Output unreadable, wrong stream count, no duration, or accurate video length outside tolerance |
| `CANCELLED` | Internal | Surfaced as a `cancelled` outcome |
| `IO_ERROR` | `failed` outcome | Other I/O errors |
| `INTERNAL` | `failed` outcome | A job task crashed; reported, never silently dropped |

New in 0.2.0: `TIER_UNAVAILABLE` (a forced `gpu` or `ai` tier cannot be used; error, exit 3),
`PRESET_UNKNOWN` (error, exit 3), `HDR_UNSUPPORTED` (`--hdr keep` with a preset that cannot keep
HDR; error, exit 3) and `LIMIT_EXCEEDED` (a preset's size or duration limit would be exceeded;
warning).

New in 0.3.0: `TARGET_UNKNOWN` (error, exit 3), `BUDGET_UNREACHABLE` (error: exit 1 per job with
`detail` `{fits_secs, best_bytes}`, or exit 3 at plan time for a budget under 64 KiB with
`{min_bytes}`), and the warnings `ENGINE_FALLBACK` (an optional engine is missing; the built-in
one is used), `OVER_RECOMMENDED`, `TIMING_APPROXIMATE` and `LONG_RANGE`. `ENGINE_FAILED` errors
name the tool (`gifsicle failed: …`). `job_warning` events carry the `code` when there is one.

New in 0.4.0: `SMART_FALLBACK` (warning and notice: a smart job runs in accurate mode, with
`detail.reason`), `SMART_UNAVAILABLE` (error with `--no-smart-fallback`: exit 3 at plan time, or
a failed job when the seam check fails) and `SMART_NOT_APPLIED` (notice: smart was asked for an
upscale or GIF job).

New in 0.5.0 (feature 005, a fit): `RANGE_TOO_LONG` (error, exit 3; `detail.len` and
`detail.max_length` in seconds), `FIT_LOWERED` (notice: the size or the audio bitrate was
lowered to fit), `FIT_TRIMMED` (notice: the range was shortened; `detail.from` and `detail.to`, its length
before and after in seconds) and `FIT_FAILED` (a failed job, exit 1: still
over the cap after the last retry; `detail.cap` and `detail.attempts`, each
`{video_kbps, bytes}`). For a fit, `BUDGET_UNREACHABLE` carries `detail.min_cap`, the smallest
cap that fits the range.

New in 0.6.0 (feature 006, cut lists): `NO_CHAPTERS` (a video given `--chapters` has none, or
none left after the selection: a warning, and the error with exit 5 when nothing at all was
planned). Every cut-list and timecode error is `INVALID_INPUT` (exit 3) with the file and line,
or the event.

## `rmedia gif --list-targets --json`

```json
{"schema":1,"type":"targets","targets":[{"id":"reddit-post","name":"Reddit post","verified":true,
  "budget":{"soft":8000000,"hard":100000000},"width":{"landscape":720,"portrait":480},"fps":15,
  "…":"…","source":"builtin"}],"problems":[]}
```

> **Unverified:** the `failed`, `cancelled` and `INTERNAL` outcomes above are documented from code
> and from the contract tests (`crates/rmedia-cli/tests/`, `crates/rmedia-core/tests/cancel.rs`,
> `tests/us3_batch.rs`). They were not reproduced by hand for this page.
