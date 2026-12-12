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

## US2 notes, 2026-12-11

- **004 limitation (not 006):** 29.97 fps MKV smart cuts fall back to accurate mode with reason
  `VFR`. MKV stores millisecond times, so the frame spacing alternates 33 and 34 ms, and smart
  cut's even-spacing check (`frame_duration`, slack 2 µs) reads it as variable. Output is still
  frame-exact (accurate). A fix would allow the container's time-base rounding in that check.
  Roadmap candidate; not needed for 006.
- The half-frame bias (R5) was not added: the frame matrix is exact without it (research R5).

## US2 story review (T033), 2026-12-11

Scope: `git diff bd75853` (US2: timecode, frame numbers, `--start-timecode`). Reviewers:
`security-auditor`, `senior-code-reviewer` (read-only).

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| S2-M1 | security | Medium | `frame_times_until` had no overall cap: `99999999f` on a (claimed) VFR file scanned the whole file, one ffprobe per minute, every time kept in memory, with an O(frames) count per chunk | Fixed: stops past 5,000,000 frames or 30 s (like the keyframe index) with "use timecode or a clock time" (`INVALID_INPUT`, exit 3); the count runs only once enough frames are known |
| S2-M2 | security | Medium | An empty 60 s chunk ended the scan even when the duration was known, so a slideshow or a paused screen capture gave a false "past the last frame" | Fixed: an empty chunk ends the scan only without a duration (as the keyframe index does) |
| S2-L3 | security | Low | `TimeError` echoed cut-list text, escapes included, to the terminal | Fixed: the input is shown through `display_safe`; test `errors_echo_the_input_without_escapes` |
| S2-L4 | security | Low | `frames_needed` could overflow `+ 16` on absurd times and rates | Fixed: saturating add |
| S2-L5 | security | Low | `frame_to_timecode` truncated frames above 65,535 per second | Fixed: clamped |
| C2-H1 | senior | High | `TimeBase::from_probe` chose `r_frame_rate` 30/1 over a 29.97 average: the 0.1% gap sits on the 0.1% tolerance (float `0.000999…`), so drop-frame was refused and cuts drifted a frame per 1000 | Fixed: both rates snapped first, then compared within 0.05% (`choose_rate`, test `the_rate_is_chosen_after_snapping`) |
| C2-M2 | senior | Medium | `frames_needed` under-read on VFR: a timecode start with an `Nf` length counted from frame 0, and a clock start used a ×1.1 estimate | Fixed: the read retries with a doubled bound until it covers every clip or reaches the end; an `Nf` length on VFR counts real frames from the start's first frame (test `vfr_lengths_in_frames_after_any_start`) |
| C2-M3 | senior | Medium | The frame matrix was narrow (one pair, 6 s files) | Fixed: 30 consecutive starts on a 90 kHz TS starting at one hour, and a drop-frame cut across a minute boundary, checked frame by frame |
| C2-M4 | senior | Medium | A drop-frame length (`-d 00:01:00;00`) went through label rules | Fixed: refused with the reason; documented in `contracts/time-grammar.md` |
| C2-L5 | senior | Low | CSV `start_timecode`: a blank cell on one row of a video and a value on another | Kept, documented: a per-video setting, so a blank cell takes the value of the video's other rows (spreadsheet-friendly); two different values are an error. The rule is now in `contracts/manifest.md` |
| C2-L6 | senior | Low | `frame_times_in_chunks` counted with `range().count()` per chunk | Fixed with S2-M1; the 1–2 B-frames a last chunk misses sit after every counted frame (comment added) |
| C2-L7 | senior | Low | `SNAP` lacked 47.952 and 119.88 | Fixed |
| C2-L8 | senior | Low | "past the last frame" could hint more | Kept: the message already gives the frame count |
| T033-1 | found while testing C2-M3 | High (pre-existing since 0.1.0) | An MP4 with a timecode track (camera footage) failed every fast, accurate and smart clip: `-map_metadata 0` copied the `timecode` tag, the muxer added a `tmcd` track and the stream-count check refused the output. The copied tag was also stale (the source's first frame, not the clip's) | Fixed: clips, smart joins, fit encodes and trimmed upscales drop the `timecode` tag; clip verification counts media streams only, as upscale's already did (test `sources_with_a_timecode_track_cut_in_every_mode`). Writing the clip's own start timecode instead is a roadmap candidate |

CI run 48816433271 (bd75853, US1): every job passed except `ubuntu-24.04, distro ffmpeg 6.1`,
where `offset_video_keeps_chapters_on_the_container_timeline` read a video start of 0. ffmpeg
6.1 ignores `-itsoffset` on lavfi inputs, so the fixture had no offset; it now shifts the video
with `setpts` (checked on 6.1 and the bundled engine). Test-only; no product change.

## US3 story review (T042), 2026-12-11

Scope: the EDL import (`cutlist/edl.rs`, `plan_list`, `--list-kind`, `--edl-source`).
Reviewers: `security-auditor`, `senior-code-reviewer` (read-only). No high findings.

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| S3-M1 | security | Medium | `&s[..s.len().min(24)]` in timecode messages split a multibyte character: a long non-ASCII token panicked | Fixed: messages take the first 24 characters (`excerpt`); test `non_ascii_tokens_are_errors_not_panics` |
| S3-M2 | security | Medium | No event cap: a 16 MiB EDL holds ~300,000 events, each a job per input | Fixed: more than 50,000 events is refused (`MAX_EVENTS`) |
| S3-L3 | security | Low | `list_identities` was quadratic and unbounded | Fixed: a set, at most ten names then "and N more" |
| S3-L4 | security | Low | `is_invisible` missed U+061C, U+00AD, U+034F, U+180E, U+FFF9–FFFB and tag characters | Fixed |
| S3-L5 | security | Low | A clip name `.`/`..` broke a `{name}`-only template | Fixed: becomes `clip` |
| S3-L6 | security | Low | Warnings printed without `display_safe` | Fixed |
| S3-L7 | security | Low | FCM matched by substring | Fixed: the known spellings only (with C3-M4) |
| S3-L8 | security | Low | `detect_kind` read the whole file | Fixed with C3-M5 |
| C3-M1 | senior | Medium | A source out before the source in aborted the whole EDL, even with the `M2` that explains a reverse | Fixed: with an `M2`, `EDL_SPEED_CHANGE`; without, an error for that line (all reported together, in line order) |
| C3-M2 | senior | Medium | Fade from black (`BL` then `D`) with only `FROM CLIP NAME`, and tools writing FROM after each line, named the incoming clip wrongly and split the identity | Fixed: after a generator the FROM names the incoming clip; per-line FROM comments name their own line; test `transition_names_from_black_and_per_line` |
| C3-M3 | senior | Medium | "Every event outside the video" matched an error message's text | Fixed: `TimeBase::before_start`; test `mixed_events_are_reported_one_by_one` |
| C3-M4 | senior | Medium | No `FCM:` line and `;` timecode read as non-drop (up to 1.8 s off) | Fixed: until an FCM line, `;` means drop-frame; `;` under NON-DROP is a note |
| C3-M5 | senior | Medium | `detect_kind` read the whole file, fell back to a clip list on an oversized `.edl`, and missed headerless EDLs | Fixed: the extension first, then the first 4 KiB; an event-shaped first line is an EDL |
| C3-M6 | senior | Medium | "matches no input" when the matching input's events all failed | Fixed: a matched flag per EDL; test `a_matching_input_with_failing_events_is_not_called_unmatched` |
| C3-L1 | senior | Low | `M2 030.0` on 29.97 counted as a speed change | Fixed: 0.2% tolerance |
| C3-L2 | senior | Low | A malformed `M2` was an error | Fixed: a note; case-insensitive |
| C3-L3 | senior | Low | Implied-rate note could fire on 5 events | Kept: a note only; it also requires a standard rate below the video's |
| C3-L4 | senior | Low | Any 3–4 character "extension" was dropped (`Dr.Who` → `Dr`) | Fixed: known media extensions only, in names and matching |
| C3-L5 | senior | Low | `C 000` (9 fields) refused | Fixed |
| C3-L6 | senior | Low | `--edl-source` with several inputs lists `EDL_OTHER_SOURCE` per input | Kept: per R4, each input reports what it skipped |
| C3-L7 | senior | Low | `--edl-source` with `--list-kind clips` exited 2 only after reading | Fixed: checked first |

## ffmpeg 6.1 and MKV (CI run 48833591753), 2026-12-11

The distro ffmpeg 6.1 job (the minimum supported engine) failed the SC-001 frame matrix on MKV
sources only: below 50 fps the cut loses its last frame (`-ss 2.12 -t 2.16` on 25 fps MKV
gives 53 frames; the bundled n7 engine gives 54, and `-t 2.161` gives 54 on 6.1); at 50 fps
and above the window starts and ends one frame early. Both come from 6.1 rounding to MKV's
millisecond timestamps; MP4 is exact on both engines. Exact frames stay a bundled-engine
guarantee (like the other exact-timing checks, `bundled_engine()`); on other engines the tests
allow one frame at either end on MKV (`frames_ok` in `tests/cutlist_frames.rs`). A fix on the
cut side (padding `-t` on old engines) is roadmap work, not 006 scope.

## US4 story review (T052), 2026-12-11

Scope: YouTube chapter text (`cutlist/youtube.rs`), LosslessCut CSV (`cutlist/losslesscut.rs`,
a strict RFC 4180 reader), `detect_kind`, and `plan_list` for non-EDL lists.
Reviewers: `security-auditor`, `senior-code-reviewer` (read-only). No high findings.

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| S4-M1 | security | Medium-High | One issue per bad line, uncapped: a 16 MiB file with an error on every line was OOM-killed at ~8 GB (YouTube, CSV; the EDL and clip-list readers had the same loop) | Fixed: reading stops after 100 problems (`MAX_ISSUES`) in all four readers; measured 0.02 s / 40 MB |
| S4-M2 | security | Medium | The CSV reader built every row before the 50,000-entry check (~900 MB on 4M rows); 16M commas made 16M cells | Fixed: stops past the entry cap or the issue cap, drops blank rows, refuses more than 1,000 columns; measured 0.09 s / 62 MB |
| S4-L3 | security | Low-Medium | A huge frame number echoed the whole cell in its error (16 MB line) | Fixed: a 24-character excerpt |
| S4-L4 | security | Low | A `..` title or name broke a `{name}` template (fixed only for EDLs in US3) | Fixed: `entry_name` shared by both readers; dot-only names become `clip` |
| S4-L5 | security | Low | One warning per short chapter (up to 50,000) | Fixed: ten, then "and N more" |
| C4-M1 | senior | Medium | `0:00. Intro` refused, though the code meant to accept it | Fixed, with a test |
| C4-L2 | senior | Low | A run of separators was stripped (`0:00 -5 degrees` → `5 degrees`) | Fixed: one separator standing alone |
| C4-L3 | senior | Low | A LosslessCut header after blank lines, or quoted, was not recognised | Fixed in `parse` and `detect_kind` |
| C4-L4 | senior | Low | The tag-column note repeated per input | Fixed: a list's notes and warnings once |
| C4-L5 | senior | Low | A lone CR file gave an error per row with wrong lines | Fixed: one file-level error |
| C4-L6 | senior | Low | Messages showed untrimmed cells | Fixed |
| C4-L7 | senior | Low | Missing tests (start past the end, a shared list, an end past the video, `0:00.`, late header) | Added (`lists.rs` `edges_against_the_video`, unit tests) |
| C4-L8 | senior | Low | T049 still named the `csv` crate | Fixed (and research R8 revised) |

Kept (design notes, not defects): warnings use `INVALID_INPUT` at warning severity; a list
entirely past the video gives per-line errors, not one summary (R7).

## US5 story review (T061), 2026-12-11

Scope: `ClipRequest.from`, `cutlist/expand.rs` (`expand`, `chapter_rows`, `resolve_field`),
manifest `chapters`/`cut_list`/`from` in JSON and CSV (readers, writers, `CutListPolicy`), the
dry-run warning origins, the desktop's `resolve_time`, `chapters`, `load_cut_list`,
`cut_by_chapters` and expanding `load_manifest`, and the UI (Import cut list…, Cut by chapters…,
origin labels, transition badges, reorder, resolved times).
Reviewers: `security-auditor`, `senior-code-reviewer` (read-only).

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| C5-H1 | senior | High | The desktop dropped a video's `start_timecode` (`merge` copied only options and clips), so a manifest's timecode clips planned against the file's own track, unlike the CLI; `resolve_time` ignored it too | Fixed: `VideoEntry.start_timecode`, kept by `merge`; `resolve_time`/`resolve_field` take the override; the resolved-time cache is keyed by it. Tests: vitest (merge, the call), bridge (`00:00:10:12` at a `00:00:10:00` start is 0.48 s) |
| C5-H2 | senior | High | `ensureResolved` re-asked for every value still in flight on each re-render (N² ffprobe runs on a large import), failures were retried forever, and `resolve_time` used the uncached probe | Fixed: one request per value (in-flight set), failures kept, the cached probe. Test: two concurrent calls make one request |
| S5-M1 | security | Medium | Opening a manifest probed every `chapters`/`cut_list` source it named, any path (an existence check and probe errors for e.g. `/etc/shadow`) | Fixed: such a source must be a video file the app may read, else refused unprobed. Bridge test |
| S5-M2 | security | Medium | A manifest could read any file inside a picked folder as its `cut_list` (a key, a `.env`), and parse errors quote lines | Fixed: a picked file, or a `.txt`/`.edl`/`.csv` in a picked folder. Bridge test (`picked/id_key` refused, its contents not shown) |
| C5-M1 | senior | Medium | `editTime` patched the clip at the old index after its await; a move or removal meanwhile edited another row | Fixed: the clip is found again after the call; if it changed, the field says so. Vitest |
| C5-M2 | senior | Medium | A value the source refused showed "…" forever | Fixed: the reason, in the danger colour, under the field |
| C5-M3 | senior | Medium | Expansion planned with the default `on_exists` (skip/error), so outputs that collide could refuse an import | Fixed: expansion plans with `rename` (names are kept; only paths would change) |
| C5-M4 | senior | Medium | The CSV writer dropped chapter titles (a titles-only selection could not be read back) | Fixed: with titles, the cell holds the JSON manifest's object, read back the same way. Unit test |
| C5-L1 | senior | Low | `needsSource` was narrower than the core grammar (`1:2:3;4`) | Fixed |
| C5-L2 | senior | Low | A finished import closed whichever dialog was open; Escape closed a busy dialog | Fixed |
| C5-L3 | senior | Low | Row error marks stayed on a position after a move or removal | Fixed: the video's marks are cleared |
| C5-L4 | senior | Low | A doc comment was left above `source_names` | Fixed |
| C5-L6 | senior | Low | `contracts/tauri-commands.md` drifted (`CutImport`, `ResolvedField`, `expand_for_source`) | Fixed; `manifest.md` gains `from` and the titles cell |
| S5-L3 | security | Low | Picked lists of every kind share one allow-list set | Kept: the user picked the file either way |
| S5-L4 | security | Low | The cut list's path is checked canonicalized, then read by its written path | Fixed in Phase 8 (T062): the policy returns the checked canonical path, and that path is read (see P8-1) |
| C5-L5 | senior | Low | EDL source names are shown `display_safe`, then matched raw | Kept: rewrites only control and bidi characters, not seen in real reel names |
| C5-L7 | senior | Low | A source whose every entry is skipped expands to no clips | Kept: `runnable()` leaves it out of planning; the skips are in the report |

Known difference (documented in the contract and `validation.md`): expanded chapters take
`{index}` from the row's position, not the chapter number. `cutlist::expand_for_source` in the
tasks became `cutlist::expand::expand` (whole requests, so SC-006 parity uses the real planner).
YouTube and LosslessCut entries now carry `Origin::ListLine` as the contract says, and dry-run
text warnings print their origin.

## Phase 8 findings (T062, while writing the docs)

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| P8-1 | docs check | Medium | The manifest cut-list rule tested the extension of the path as written, not the file it resolves to: a link `cuts.txt` → `id_key` in a picked folder was read, and its parse error quoted the key's first line | Fixed: `CutListPolicy` returns the path to read; the desktop judges and returns the canonical path (closes S5-L4 too). Bridge test (Unix): the link is refused and nothing of the key is shown |
| P8-2 | docs check | Low | `load_cliplist`'s refusal still named the removed **Import list…** button | Fixed: **Import cut list…** |
| P8-3 | docs check | Question | On a drop-frame video (start `01:00:00;00`), typed non-drop timecode (`01:00:01:00`) counts 30 labels a second from the DF start's frame, so it lands on frame 138 (4.6 s), not about 1 s. The spec doesn't say how `:` and `;` mix | Settled by T064 C8-M1: refused |

## Final review (T064, 2026-12-11)

Senior code review of the whole feature (architecture, FR-005, `plan/cutsource.rs`) and security
audit of the parser surface and the desktop allow-list end to end. No high findings.

| # | From | Severity | Finding | Outcome |
|---|---|---|---|---|
| C8-M1 | senior | Medium | Drop-frame and non-drop labels were subtracted as one count, both ways: `01:00:01:00` on a `01:00:00;00` video landed 4.6 s in; a DF EDL on a 29.97 file tagged `01:00:00:00` landed ~3.6 s/h off or was "before the start" | Fixed: `TimeBase::mismatch` refuses a position in the other flavour than the start timecode, with the remedy (`;`/`:` or `--start-timecode`); `before_start` ignores mismatches; an EDL whose `FCM` differs gets one error (`edl_mismatch`, in `plan_list`). Tests: `timebase` (both directions), `cutlist_us3` (one error, and a restated start works); `two_inputs_each_cut_their_own_events` now gives the DF source its own `FCM: DROP FRAME` |
| C8-L1 | senior | Low | Every clip drops the `timecode` tag (since `ea0e0ce`), MKV/MOV too, and the notes only mentioned MP4 | Documented: 0.6.0 notes › Behaviour Changes (roadmap item 29 for the real start timecode) |
| C8-L2 | senior | Low | `plan_list` does eight jobs in ~140 lines | Kept: a pure refactor with no bug behind it; after 0.6.0 |
| C8-L3 | senior | Low | `clock(c)` evaluated twice per clip, with an `unreachable!` invariant | Kept: no bug today; with C8-L2 |
| C8-L4 | senior | Low | The implied-rate note fires from 5 events | Kept: a note only (C3-L3) |
| S8-L1 | security | Low | `load_cut_list` and `load_cliplist` checked the picked list's canonical key but read the written path | Fixed: `Allowed::list_path` returns the checked canonical path, which is read |
| S8-L2 | security | Low | On Windows, a manifest's `\\server\…` cut list or video made the app touch that server (NTLM hash) when opened | Fixed: `is_network_path` refuses UNC and `\\?\UNC` paths by their text, before any file system call, for cut lists and manifest videos. Unit test (Windows cases under `cfg(windows)`) |
| S8-L3 | security | Low | The CSV formula guard missed a leading tab or CR | Fixed: both added; round-trip unit test |
| S8-L4 | security | Low | YouTube and LosslessCut names kept bidi and control characters (EDL names didn't) | Fixed: `entry_name` turns line breaks and tabs into spaces and applies `display_safe`. Unit tests |
| S8-L5 | security | Low | No cap on total jobs (entries × inputs): 50,000 entries × 10 inputs didn't plan in 300 s | Kept for after 0.6.0 (roadmap): the per-clip planning cost predates 006; a total cap needs its own error and limit |
| S8-L6 | security | Low, pre-existing | A manifest video named `x.mp4` that is a link to a non-video becomes probeable | Kept: no content leak (ffprobe fails, nothing quoted); roadmap |

FR-005 confirmed by the senior review: a new form is recognised only with `f`, `;` or four
numeric fields, none of which parsed before. The security audit fuzzed 300 hostile files across
all five kinds and extreme timecodes and frame numbers: no panics.
