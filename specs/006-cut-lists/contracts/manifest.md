# Contract: Manifests (FR-015)

Additions only; every manifest valid today reads the same (FR-020). The desktop writes these
fields and reads them back unchanged.

## JSON

A video entry may have exactly one of `clips`, `chapters` or `cut_list` (or none, for whole-video
jobs, as today):

```json
{ "videos": [
  { "input": "talk.mkv", "chapters": "all" },
  { "input": "talk2.mkv", "chapters": { "numbers": "2,4-6", "titles": ["Q&A"] } },
  { "input": "a.mov", "cut_list": { "path": "cuts.edl", "kind": "edl", "edl_source": "clip_A" },
    "options": { "mode": "smart" } },
  { "input": "b.mp4", "start_timecode": "01:00:00:00",
    "clips": [ { "start": "01:00:10:12", "end": "01:00:20:00", "name": "tc" },
               { "start": "250f", "duration": "+150f" } ] }
]}
```

| Field | Level | Values | Notes |
|---|---|---|---|
| `chapters` | video | `"all"`, or `{ "numbers": "2,4-6", "titles": [..] }` | |
| `cut_list` | video | `{ "path", "kind"?, "edl_source"? }` | `kind` as `--list-kind` (default `auto`); `path` relative to the manifest |
| `start_timecode` | video | timecode or `"none"` | as `--start-timecode` |
| `start`, `end`, `duration` | clip | strings may use the new forms | numbers stay seconds |

Errors use today's `JsonPath` origins (`videos[2].cut_list.kind`); errors inside the cut-list
file use its own `file:line`.

## CSV

New optional columns, after the existing ones: `chapters`, `cut_list`, `cut_list_kind`,
`edl_source`, `start_timecode`. A row with `chapters` (`all` or a number selection) or `cut_list`
expands to that video's clips; it must leave `start`, `end`, `duration` and `name` empty (an
error with the line otherwise). Clip rows' time cells take the new forms.
