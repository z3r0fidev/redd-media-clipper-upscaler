# Contract: Desktop Commands (FR-019, SC-006)

New Tauri commands; each is a thin call into `rmedia-core` (constitution I). Paths go through the
existing allow-list (`ops/allowed.rs`): a cut-list file is allowed once the user picks it, as clip
lists are today.

| Command | Arguments | Returns | Core call |
|---|---|---|---|
| `resolve_time` | `text`, `path` (the source), `end: bool` | `{seconds, frame?, written?}` or an error message | `TimeRef::parse` + `TimeBase::from_probe` + `resolve` |
| `chapters` | `path` | `[{number, start, end, title}]` (empty when none) | `probe` (chapters) |
| `load_cut_list` | `path`, `kind` (`auto`…), `sources: string[]`, `edlSource?` | a `Manifest` of **explicit clips**, each with its `from` origin (and transition), plus the skipped entries | `cutlist::load` + `cutlist::expand_for_source` |
| `cut_by_chapters` | `sources: string[]`, `select?`, `titles?` | a `Manifest` of explicit clips, one per chapter, with `from` | `probe` + `cutlist::expand_for_source` |

`load_manifest` also expands manifests that declare `chapters` or `cut_list` into explicit clips
(research R10), so every queue row has times, a name and an origin, and can be edited like any
other row. A `cut_list.path` inside a manifest is read only if the allow-list permits it.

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
