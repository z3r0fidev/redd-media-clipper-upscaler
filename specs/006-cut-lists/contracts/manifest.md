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

Clips may also carry an informational `"from"` object (an `Origin`, as in json-output.md). The
desktop writes it for imported clips; rmedia ignores it for cutting and keeps it when reading and
writing, so a desktop manifest reads back unchanged. `RawVideo` keeps `deny_unknown_fields`, with
`clips`, `chapters` and `cut_list` mutually exclusive.

Errors use today's `JsonPath` origins (`videos[2].cut_list.kind`); errors inside the cut-list
file use its own `file:line`.

## CSV

New optional columns, after the existing ones: `chapters`, `cut_list`, `cut_list_kind`,
`edl_source`, `start_timecode`, then `from` (a clip's origin as JSON, written by exports). A row
with `chapters` (`all`, a number selection, or the JSON object `{"numbers": …, "titles": […]}`
for titles) or `cut_list`
expands to that video's clips; it must leave `start`, `end`, `duration` and `name` empty (an
error with the line otherwise). Clip rows' time cells take the new forms. `start_timecode` is
per video: a blank cell takes the value another row of that video gives (`none` included), and
two different values for one video are an error with the line.

Both writers (`manifest_json::write` and the CSV writer) write a time as the text the user wrote
(`TimeRef::written()`), and write `chapters`, `cut_list`, `start_timecode` and `from`.

Security: a `cut_list.path` is read only through `input::read_capped` (16 MiB). The desktop only
reads one that the user picked or that sits under an allowed folder (the allow-list in
`ops/allowed.rs`), because parse errors quote lines from the file.
