# 006 cut lists: progress and review findings

## US1 story review (T020), 2026-12-11

Scope: `14e5d82..35a9c35` (foundation T008–T011 and US1). Reviewers: `senior-code-reviewer` and
`security-auditor` (read-only). No high findings.

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| S-M1 | security | Medium | `Ts::hms_millis` overflowed on a chapter time of `i64::MAX` (panic in debug, negative names in release) | Fixed: saturating add; test `the_largest_time_formats_without_overflow` |
| R-M1 | review | Medium | Chapter titles reached JSON origins (`jobs[].origin`, `cut_lists[].skipped[].origin`) with control characters | Fixed: the origin carries the `display_safe` title; unit and CLI tests |
| R-M2 | review | Medium | A video whose selected chapters were all empty planned nothing and exited 0 | Fixed: a `NO_CHAPTERS` warning ("no chapters with a length"), so exit 5 when nothing was planned; test `only_empty_chapters_is_exit_5` |
| R-M3 | review | Medium | `cut_lists[].clips`/`skipped` didn't say where a chapter that fails planning goes | Decided and documented in contracts/json-output.md: `clips` = planned jobs; failures are `issues[]` errors |
| R-M4 | review | Medium | Missing tests: mixed errors' exit code, the `cut_lists[]` shape, select + title together, `--verbose` `NOT_SELECTED` | Added to `cli-tests/chapters.rs` |
| S-L1 | security | Low | Bidi overrides, zero-width characters and the BOM passed `display_safe` and file names | Fixed: `cutlist::is_invisible`, used by both |
| S-L2 | security | Low | OSC/DCS/APC payloads were printed as text | Fixed: skipped to BEL or ST |
| S-L3 | security | Low | No cap on chapters per source; `free_name` is O(n²) stats with a `{name}`-only template | Open: low; the default template has `{index}`. Revisit with US3/US4's large cut lists |
| S-L4 / R-L | both | Low | A title of `.`/`..` broke a `{name}`-only template | Fixed: dot-only titles get `Chapter NN` |
| S-L5 | security | Low | The raw timecode tag isn't sanitised | Fixed in T024: a tag that isn't timecode is shown through `display_safe`; one that parses holds digits and separators only |
| R-L5 | review | Low | Chapter numbers shifted when an unreadable chapter was dropped | Fixed: numbered in file order before filtering |
| R-L6 | review | Low | Title matching was ASCII-only | Fixed: Unicode lowercase on the shown title |
| R-L7 | review | Low | `--chapters-title ""` selected only untitled chapters | Fixed: a usage error (exit 2) |
| R-L8 | review | Low | Usage-error output format; exit 5 from `batch` | No change: other usage errors also go to stderr; `batch` exit 5 is in contracts/cli.md (tested in T057) |

Checks after the fixes: core unit tests 350, `cutlist_us1` 6, `probe_006` 4, CLI 82 (chapters 11), clippy
clean, MinGW Windows check clean. CI on Linux and Windows: waiting for the push.
