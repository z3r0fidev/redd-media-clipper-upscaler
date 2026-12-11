# Contract: Desktop Commands (FR-019, SC-006)

New Tauri commands; each is a thin call into `rmedia-core` (constitution I). Paths go through the
existing allow-list (`ops/allowed.rs`): a cut-list file is allowed once the user picks it, as clip
lists are today.

| Command | Arguments | Returns | Core call |
|---|---|---|---|
| `resolve_time` | `text`, `path` (the source), `end: bool` | `{seconds, frame?, written?}` or an error message | `TimeRef::parse` + `TimeBase::from_probe` + `resolve` |
| `chapters` | `path` | `[{number, start, end, title}]` (empty when none) | `probe` (chapters) |
| `load_cut_list` | `path`, `kind` (`auto`…), `sources: string[]`, `edlSource?` | a `Manifest` (as `load_cliplist`) with `cut_list` entries | `cutlist::load` |
| `cut_by_chapters` | `sources: string[]`, `selection?` | a `Manifest` with `chapters` entries | none (builds the manifest) |

`parse_time` and `parse_end` keep their signatures: they still reject timecode and frames without
a source, and the time fields call `resolve_time` when a source is selected.

## UI

- Source menu: **Cut by chapters…** (lists the chapters with a check box each; all checked).
- Queue menu: **Import cut list…** with a kind picker (Auto, Clip list, YouTube chapters, EDL,
  LosslessCut CSV, LosslessCut CSV (frames)); EDLs with several sources ask which.
- Time fields accept timecode and `Nf`; the field shows the resolved clock time underneath.
- Queue rows show the origin (`chapter 3 "Setup"`, `cuts.edl event 002`, `chapters.txt:4`) and
  a transition badge.
- The queue is planned with the same core `plan` as the CLI, so the same input gives the same
  clips (SC-006, checked by a `bridge.rs` test).
