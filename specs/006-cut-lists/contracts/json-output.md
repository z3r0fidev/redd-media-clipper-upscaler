# Contract: JSON Output (FR-017, FR-018)

Additions to `--dry-run --json` (`type: "plan"`) and to run results; `"schema": 1` stays, keys are
only added (docs/api/json-output.md rules).

## `jobs[]`: new keys

```json
{"id":2,"source":"/w/a.mov","output":"/w/clips/a_002_clip_B.mov","status":"planned","mode":"accurate",
 "requested":{"start":8.32,"end":8.72},
 "origin":{"kind":"edl_event","file":"/w/cuts.edl","line":6,"event":2,"reel":"TST","clip_name":"clip_B"},
 "written":{"start":"01:00:08:08","end":"01:00:08:18"},
 "frames":{"start":208,"end":218},
 "transition":{"kind":"dissolve","frames":10},
 "warnings":[]}
```

| Key | When | Shape |
|---|---|---|
| `origin` | always | today's `Origin` (`cli`, `gui`, `line`, `json_path`) plus `chapter {number, title}`, `edl_event {file, line, event, reel, clip_name}`, `list_line {file, line, list_kind}` |
| `written` | a start or end was timecode or `Nf` | `{start, end}`, strings or null |
| `frames` | a start or end was timecode or `Nf` | `{start, end}`, 0-based frame numbers or null |
| `transition` | EDL `D`/`W` incoming events | `{kind: "dissolve"\|"wipe", frames}` |

`origin` is new on every job; clients that ignore unknown keys are unaffected. The CLI builds
job JSON in `render.rs` (`job_doc`), so `origin` is added there. Issue origins stay flattened as
today (`file`, `line`, `json_path`), and `origin_fields` gains the `chapter`, `edl_event` and
`list_line` variants. `requested` always holds the exact times (never the half-frame bias of
research R5). Titles and names in JSON and text have control characters removed.

## `cut_lists[]`: new top-level array

One entry per cut-list source in the plan (chapters or file), in source order:

```json
"cut_lists":[{"source":"/w/a.mov","kind":"edl","file":"/w/cuts.edl","title":"dissolve test",
  "fcm":"non_drop","start_timecode":"01:00:00:00","frame_rate":"25/1","vfr":false,
  "clips":2,
  "skipped":[{"origin":{"kind":"edl_event","file":"/w/cuts.edl","line":5,"event":2,"reel":"TST","clip_name":"clip_A"},
              "code":"EDL_TRANSITION_OUTGOING","message":"the outgoing side of a dissolve has no length"}],
  "notes":["2 tag columns ignored"]}]
```

`kind`: `chapters`, `clips`, `youtube`, `edl`, `losslesscut`, `losslesscut-frames`. `fcm`: EDL
only. Skip codes: data-model.md. Absent when the plan has no cut-list source (plans of 0.5.0
inputs are unchanged apart from `origin`).

`clips` counts the jobs planned from the source (including ones `on_exists: skip` will skip);
`skipped` lists entries that give no job by design (the skip codes). A selected entry that fails
planning (for example, past the end of the video) is in neither: it is an `issues[]` error. A
source whose selected chapters are all empty also gets a `NO_CHAPTERS` warning (exit 5 when
nothing at all was planned).

## Errors

Parse errors are `issues[]` entries with `code: "INVALID_INPUT"` and the file and line, as today.
`NO_CHAPTERS` is a new issue code (exit 5 when it's the only outcome).
