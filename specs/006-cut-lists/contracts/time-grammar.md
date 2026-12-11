# Contract: Time Grammar (FR-001 to FR-005)

Everywhere a time is accepted (`-s`, `-e`, `-d`, clip-list lines, JSON and CSV manifests, the
desktop's time fields) the grammar below applies. Rows 1–6 are today's grammar, unchanged
(FR-005). Rows 7–9 are new. Decisions: [research.md](../research.md) R1–R3.

| # | Form | Example | Meaning | Needs the source |
|---|---|---|---|---|
| 1 | seconds | `90`, `90.5` | seconds | no |
| 2 | clock | `1:30`, `01:30.5` | minutes, seconds | no |
| 3 | clock | `00:01:30.500`, `00:01:30,500`, `00:01:30.50` | hours, minutes, seconds, fraction | no |
| 4 | units | `1h2m3.5s`, `500ms` | units, largest first | no |
| 5 | `end` | `end` | end of the video (ends only) | no |
| 6 | duration | `+15`, `+1:00` | a length (ends only) | no |
| 7 | NDF timecode | `01:00:10:12` | hours, minutes, seconds, frames | frame rate, start timecode |
| 8 | DF timecode | `00:09:59;28` | drop-frame, 29.97/59.94 only | frame rate, start timecode |
| 9 | frame number | `1234f`, `+150f` | 0-based frame; with `+`, a length in frames | frame rate (VFR: frame index) |

## Classification (in this order)

1. `end` → row 5. A leading `+` → a duration of the rest (rows 1–4, 7–9).
2. Ends in `f`, the rest all digits → row 9.
3. Exactly four numeric fields, and the last separator is `;` → row 8; is `:` → row 7.
4. Otherwise today's rules (rows 1–4). A `.` or `,` before the last field is always a fraction
   (Clarification 2).

## Errors (exit 3, the message names the field or file and line)

| Input | Message (gist) | When |
|---|---|---|
| `00:61:00:00`, `24:00:00:00` | minutes/seconds over 59; hours over 23 | parse |
| `00:00:10;12;3`, `00;00:10:12` | `;` only before the frames | parse |
| `12.5f`, `-5f`, `f12`, `1h2f` | frame numbers are whole numbers followed by `f` | parse |
| `00:00:10:25` at 25 fps | frame 25 doesn't exist at 25 fps (0–24) | resolve |
| `00:01:00;00` at 29.97 | `00:01:00;00` is skipped in drop-frame timecode | resolve |
| `00:00:10;00` at 25 fps | drop-frame timecode needs 29.97 or 59.94 fps | resolve |
| `00:59:00:00` with start timecode `01:00:00:00` | before the video's start timecode `01:00:00:00` | resolve |
| any row 7–9 on audio only | the source has no video frames | resolve |

## Resolution

- Timecode → frame `n` (R1), minus the start timecode's frames (R2; `--start-timecode` overrides)
  → `n · den / num` seconds, rounded down to the microsecond.
- `Nf` → `n · den / num`; on VFR sources, the `n`-th frame's presentation time (R3).
- A duration in timecode or frames is a length: the start timecode isn't subtracted.
- Frame-exact cut boundaries: [research.md](../research.md) R5.
