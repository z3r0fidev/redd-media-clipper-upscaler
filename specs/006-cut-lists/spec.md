# Feature Specification: Cut Lists From Timecode, Chapters and EDL

**Feature Branch**: `006-cut-lists` (work happens on `main`; no feature branch)

**Created**: 2026-12-06

**Status**: Draft

**Input**: User description: "006 cut lists from timecode, chapters and EDL: new ways to say where
to cut, feeding the existing clip/batch pipeline (and its --upscale, --gif, --fit, --mode smart
options). Scope: (1) chapter import from the source file's embedded chapters, one clip per chapter
named by chapter title; (2) YouTube chapter text import (`0:00 Intro` lines; each chapter ends where
the next starts, the last at the end of the video); (3) CMX3600 EDL import, drop-frame and
non-drop-frame, resolved with the source's frame rate; (4) SMPTE timecode (HH:MM:SS:FF and
drop-frame HH:MM:SS;FF, honouring the file's start timecode tag) and frame numbers accepted wherever
a time is accepted today (CLI, JSON/CSV manifests, desktop app); (5) LosslessCut CSV import
(`start,end,label`); (6) the dry run shows the resolved clip list (start, end, name, source of each)
before anything is encoded. Research: research/01-clipping-and-discovery.md (timecode, EDL, YouTube
chapters, LosslessCut formats; items marked [verify] still need checking). Version 0.6.0. Not in
scope: desktop crop-path editor (later 007), audio-only export, captions."

## Background

Every rmedia output (a clip, an upscale, a GIF, a budgeted Reddit video) starts from a start and
an end time. Today those times can be written only as seconds, clock times (`1:30`,
`00:01:30.500`) or units (`1m30s`), on the command line, in a clip list, or in a JSON or CSV
manifest (`docs/user/cli-guide.md`, "Write Times").

People often already have their cut points somewhere else:

- **in the video itself**, as chapters (common in downloaded videos and screen recordings);
- **in a YouTube description**, as chapter lines such as `0:00 Intro`;
- **in an editing program**, as an edit decision list (EDL) exported from DaVinci Resolve,
  Premiere or another editor;
- **in LosslessCut**, as an exported segment list;
- **as timecode or frame numbers**, copied from an editor's timeline, a broadcast log or a
  frame-by-frame player.

Today they have to retype these as clock times, which is slow and loses frame accuracy (a
timecode frame such as `:15` at 29.97 fps isn't a whole millisecond).

This feature adds those sources as **cut lists**: each is read, checked and turned into the same
list of clips that a clip list gives today. Everything after that (fast, accurate and smart
cutting, `--upscale`, `--gif`, `--fit`, manifests, the desktop queue) works unchanged.

## Clarifications

### Session 2026-12-10

- Q: When someone imports an EDL, which videos should its events be cut from? (FR-009) → A: Only
  the one video the user names; events for other clips or reels are skipped and listed with a
  reason.
- Q: Should `HH:MM:SS.FF` be dropped as a drop-frame timecode form, so that it keeps its current
  meaning of seconds with a fraction? (FR-001) → A: Yes. Drop-frame timecode is written only
  `HH:MM:SS;FF`; `00:01:30.50` still means 90.5 seconds.
- Q: When an EDL event is a dissolve or wipe, what should rmedia cut for the incoming clip?
  (FR-008) → A: The full source in–out range, transition frames included, as for a plain cut; the
  dry run notes the transition.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - One clip per chapter (Priority: P1)

A user has a two-hour recording with 20 chapters. They want each chapter as its own clip, named
after the chapter, without typing a single time. They point rmedia at the video and ask for its
chapters, and get 20 clips with the chapter titles as names.

**Why this priority**: It's the simplest new source (no file to write, no frame rate to resolve)
and the most common: chapters are already in many files. On its own it proves the whole path from
a new source to the existing pipeline, including the dry run.

**Independent Test**: Generate a test video with embedded chapters (titles with spaces, Unicode
and characters that aren't allowed in file names). Cut by chapters, and check the number of
clips, each clip's start and end against the chapter times, and each output name.

**Acceptance Scenarios**:

1. **Given** a video with 5 chapters, **When** the user cuts it by chapters, **Then** 5 clips are
   made, each starting and ending at its chapter's times and named after its chapter title.
2. **Given** chapter titles with characters that aren't allowed in file names, or two chapters
   with the same title, **When** they are cut, **Then** each output name is safe on Linux and
   Windows and no two names collide.
3. **Given** a video without chapters, **When** the user cuts it by chapters, **Then** nothing is
   cut, and the user is told the video has no chapters (a distinct exit code).
4. **Given** a selection of chapters (by number or by title), **When** the user cuts, **Then** only
   the selected chapters are cut.
5. **Given** a folder of videos, **When** the user cuts each by chapters, **Then** every video with
   chapters is cut, and every video without chapters is reported and skipped.

---

### User Story 2 - Timecode and frame numbers anywhere a time goes (Priority: P2)

A user copies in and out points from an editor's timeline (`01:00:10:12`), from a broadcast log
that uses drop-frame timecode (`00:09:59;28`), or as frame numbers from a frame-by-frame player.
They type them wherever rmedia takes a time today: the command line, a clip list, a manifest, or
the desktop app's time fields. The clip starts and ends on exactly those frames.

**Why this priority**: Frame-exact times are needed by Stories 3 and 4 (EDL and LosslessCut) and
are useful on their own. They are a new way to write a time, not a new workflow.

**Independent Test**: For sources at 23.976, 24, 25, 29.97 (drop-frame and not), 30, 50, 59.94
and 60 fps, with and without a start timecode in the file, cut ranges given as timecode and as
frame numbers, and check that the first and last frames of each output are the requested frames.

**Acceptance Scenarios**:

1. **Given** a 25 fps source, **When** the user cuts `00:00:10:12` to `00:00:20:00`, **Then** the
   clip starts on frame 262 and ends before frame 500 (the end is exclusive, as for every rmedia
   end time).
2. **Given** a 29.97 fps source and drop-frame timecode `00:01:00;02`, **When** it is used as a
   start, **Then** the clip starts on frame 1800, as the drop-frame standard defines.
3. **Given** a drop-frame timecode that can't exist (`00:01:00;00` at 29.97 fps), **When** it is
   used, **Then** it is refused with the reason, and nothing is cut.
4. **Given** a source whose file says its timecode starts at `01:00:00:00`, **When** the user cuts
   from `01:00:10:00`, **Then** the clip starts 10 seconds into the video.
5. **Given** a frame number, **When** it is used as a start or an end, **Then** frame 0 is the
   first frame of the video, and the result is the same as for the matching timecode.
6. **Given** a timecode or frame number in a JSON or CSV manifest, **When** the manifest is run,
   **Then** each clip is resolved against its own source's frame rate and start timecode.
7. **Given** a timecode or frame number for a source without video (audio only), **When** it is
   used, **Then** it is refused, because there is no frame rate to resolve it.

---

### User Story 3 - Import an editor's EDL (Priority: P3)

A user marks the good parts of a long recording in their editor and exports an EDL (CMX3600). They
give rmedia the EDL and the source video, and get one clip per event, each with the editor's in
and out points to the frame, named after the event's clip name when the EDL has one.

**Why this priority**: It's the most valuable import for people who already edit, but it builds on
Story 2's timecode and is the most complex format.

**Independent Test**: Write EDLs (drop-frame and non-drop-frame, with and without clip-name
comments, with transitions and with audio-only events) for test sources, import them, and compare
every resulting clip with the event's source in and out points.

**Acceptance Scenarios**:

1. **Given** a non-drop-frame EDL with 4 video cut events, **When** it is imported for a 25 fps
   source, **Then** 4 clips are made, each starting and ending on the frames of its event's
   source in and out points.
2. **Given** an EDL that says `FCM: DROP FRAME`, **When** it is imported for a 29.97 fps source,
   **Then** its times are read as drop-frame timecode.
3. **Given** an event with a `* FROM CLIP NAME:` comment, **When** it is imported, **Then** the
   clip is named after it; otherwise it is named after the event number.
4. **Given** an EDL whose frame-rate mode doesn't match the source (a drop-frame EDL for a 25 fps
   source), **When** it is imported, **Then** it is refused with the reason, before anything is
   cut.
5. **Given** events that aren't plain cuts of video from the source (audio-only events,
   transitions, events for other clips), **When** the EDL is imported, **Then** each is handled by
   the rules in FR-008 and FR-009, and the dry run lists every event that was skipped and why.
6. **Given** a dissolve event, **When** the EDL is imported, **Then** the incoming clip is cut
   from its source in point (the start of the dissolve) to its source out point, and the dry run
   marks it as a transition.

---

### User Story 4 - YouTube chapter text and LosslessCut lists (Priority: P4)

A user copies a video's chapter list from its YouTube description into a text file, or exports a
segment list from LosslessCut. They give rmedia the file and the video, and get one clip per line,
named from the line.

**Why this priority**: Both are simple text formats that people already have, but fewer people
use them than chapters or timecode, and they depend on the same import path as Stories 1 and 3.

**Independent Test**: Import chapter text files and LosslessCut CSV files (including empty end
times, quoted labels and labels with commas) for a test source, and compare the clips with the
lines.

**Acceptance Scenarios**:

1. **Given** chapter text `0:00 Intro`, `1:30 Setup`, `12:05 Result`, **When** it is imported for
   a 20-minute video, **Then** 3 clips are made: 0:00–1:30 "Intro", 1:30–12:05 "Setup" and
   12:05–end "Result".
2. **Given** chapter text whose lines aren't in time order, or that has lines with no time,
   **When** it is imported, **Then** it is refused with the line numbers, before anything is cut.
3. **Given** a LosslessCut CSV with an empty end time on its last row, **When** it is imported,
   **Then** that clip ends at the end of the video.
4. **Given** a LosslessCut CSV whose labels contain commas or quotes, **When** it is imported,
   **Then** each clip's name is the label as LosslessCut wrote it.

---

### User Story 5 - See the resolved list before cutting (Priority: P5)

Before cutting from any of these sources, the user wants to see exactly what will be cut: every
clip's start, end, length and name, and where each came from (which chapter, EDL event or line).
The dry run shows this, as text and JSON, and the desktop app shows the imported clips in the
queue before anything runs.

**Why this priority**: The dry run is how every rmedia feature is checked before spending time.
It is needed to trust an import, but it reports on Stories 1–4 rather than adding a source.

**Independent Test**: Dry-run each kind of source. Check that nothing is written and that every
clip is listed with its start, end, name and origin.

**Acceptance Scenarios**:

1. **Given** any cut-list source, **When** it is dry-run, **Then** every resolved clip is listed
   with its start and end (as clock time and, for timecode sources, as the original timecode),
   its length, its name and its origin, and nothing is written.
2. **Given** `--json`, **When** it is dry-run, **Then** the same facts are in a documented,
   versioned JSON block that only adds to the existing output.
3. **Given** a source with skipped entries (EDL events, empty chapters), **When** it is dry-run,
   **Then** each skipped entry is listed with its reason code.
4. **Given** the same file imported in the desktop app and given to the CLI, **When** both are
   resolved, **Then** they produce the same clips (same times, names and order).

---

### Edge Cases

- **Chapters with no length, or overlapping chapters**: a zero-length chapter is skipped and
  reported; overlapping chapters give overlapping clips, as overlapping clip-list lines do today.
- **A chapter or cut-list end past the end of the video**: clamped to the end, with a warning, as
  for clip lists today. A start past the end is an error for that entry.
- **Timecode with a frame count too large for the frame rate** (`:25` at 25 fps) or minutes or
  seconds over 59: refused with the reason.
- **Four colon-separated fields** (`01:02:03:04`) are always timecode (hours, minutes, seconds,
  frames), never hours, minutes, seconds and milliseconds.
- **A full stop before the last field** (`00:01:30.50`) is never timecode: it stays seconds with
  a fraction, as today. Drop-frame timecode needs a `;` (`00:01:30;15`).
- **Variable-frame-rate sources**: timecode uses the source's nominal frame rate (timecode counts
  nominal frames by definition); frame numbers count the frames as they are actually shown. The
  dry run says which was used.
- **Drop-frame timecode for a rate that doesn't use it** (23.976, 24, 25, 30): refused; drop-frame
  applies only to 29.97 and 59.94 fps.
- **A start timecode in the file that isn't valid**, or that is later than a requested time:
  refused with the reason, rather than giving negative times.
- **Text encodings**: cut-list files may start with a byte-order mark and use Windows line
  endings; both are accepted. Files that aren't UTF-8 are refused.
- **Very large files**: a cut-list file over the same size limit as clip lists and manifests is
  refused.
- **Chapter titles and EDL clip names** that are empty, very long or only made of characters that
  aren't allowed in file names: the output still gets a safe, unique name built from the source
  and the entry number.
- **Cancellation** while resolving frame numbers on a long variable-frame-rate source: stops
  promptly, and nothing is cut.

## Requirements *(mandatory)*

### Functional Requirements

**Writing times**

- **FR-001**: Wherever rmedia accepts a time today (CLI start, end and duration options, clip-list
  lines, JSON and CSV manifests, and the desktop app's time fields), it MUST also accept:
  - SMPTE non-drop-frame timecode `HH:MM:SS:FF`;
  - drop-frame timecode `HH:MM:SS;FF` (the `;` is the only drop-frame mark; `HH:MM:SS.xx` keeps
    its current meaning of seconds with a fraction, as FR-005 requires);
  - a frame number, written as a whole number followed by `f` (`1234f`; research R3).
- **FR-002**: Timecode and frame numbers MUST be resolved against the source they apply to: its
  frame rate, and for timecode its start timecode when the file has one. A time written as
  timecode MUST resolve to the exact start of that frame, not to a rounded millisecond.
- **FR-003**: Drop-frame timecode MUST follow the SMPTE drop-frame rule for 29.97 fps (frame
  numbers 00 and 01 skipped at the start of every minute except every tenth) and 59.94 fps (00–03
  skipped). Timecode that names a skipped frame, a frame count at or above the frame rate, or
  minutes or seconds over 59 MUST be refused with the reason.
- **FR-004**: Frame number 0 MUST be the first frame of the video, matching today's rule that time
  0 is the first video frame.
- **FR-005**: The times rmedia already accepts MUST keep their meaning. Nothing that is valid today
  may change what it resolves to.

**Cut-list sources**

- **FR-006**: rmedia MUST read a source video's embedded chapters and make one clip per chapter,
  from the chapter's start to its end, named after the chapter title. The user MUST be able to
  select chapters by number or by title.
- **FR-007**: rmedia MUST import YouTube chapter text: one chapter per line, a time then a title.
  Each chapter ends where the next starts, and the last ends at the end of the video. Lines MUST
  be in increasing time order.
- **FR-008**: rmedia MUST import CMX3600 EDL files:
  - drop-frame and non-drop-frame, as the file's `FCM` lines say;
  - one clip per video cut event, from its source in point to its source out point;
  - named from the event's `* FROM CLIP NAME:` comment when present, otherwise from the event
    number;
  - dissolve and wipe events (`D`, `W`): the incoming clip is cut over its full source in–out
    range, transition frames included, as for a plain cut, and the dry run notes that the event
    was a transition; the outgoing line of a transition, which has no length of its own, is
    skipped with a reason code;
  - other events that aren't video cuts of the given source (audio-only events, events for other
    clips or reels, FR-009) are skipped and listed with a reason code.
- **FR-009**: An EDL refers to its sources by reel and clip names. rmedia MUST apply an EDL's
  events only to the one video the user names with it; it MUST NOT look for other files by reel or
  clip name. When the EDL names more than one clip or reel, events for the others are skipped and
  listed with a reason code. When all of an EDL's video events name a single source, they all
  apply to the named video; when none of several sources matches the video's file name, the import
  is refused and the user picks one (research R4). Matching several videos by name is out of scope
  for this feature.
- **FR-010**: rmedia MUST import LosslessCut's CSV segment export (`start,end,label`, times in
  seconds or `HH:MM:SS.mmm`, an empty end meaning the end of the video, and the frame-number
  variant when the user names it; research R8), with CSV quoting rules, so that a file
  exported by current LosslessCut imports unchanged. The exact column layout MUST be confirmed
  against the current LosslessCut release during planning (`research/01` §3.2 marks it
  [verify]).
- **FR-011**: The user MUST be able to name the kind of cut list. rmedia MAY recognise a kind from
  unambiguous signs (an `.edl` file, an EDL's `TITLE:` or `FCM:` header, LosslessCut's columns),
  but a plain text file MUST NOT be guessed between a clip list and YouTube chapter text: plain
  text stays a clip list unless the user says otherwise.
- **FR-012**: A cut list MUST be checked completely before anything is cut. Every problem is
  reported with the file and line (or chapter or event number), nothing is cut, and the exit code
  is the one clip lists use today for an invalid list.

**Using the result**

- **FR-013**: The clips from any cut-list source MUST go through the existing pipeline unchanged:
  every clip mode (fast, accurate, smart), `--upscale`, `--gif`, `--fit`, output folders, naming,
  `--on-exists`, verification, progress and cancellation.
- **FR-014**: Output names derived from chapter titles, EDL clip names and labels MUST be safe file
  names on Linux and Windows and MUST NOT collide within a run; a name that can't be made safe
  falls back to the source name and the entry number.
- **FR-015**: JSON and CSV manifests MUST be able to say that a video's clips come from its
  chapters or from a cut-list file, as well as listing clips directly, with the same layering as
  other options. A manifest written by the desktop app MUST read back unchanged.
- **FR-016**: The CLI MUST offer chapter cutting and cut-list import for a single video, several
  videos and folders, as clip lists work today.

**Seeing the result**

- **FR-017**: The dry run MUST list every resolved clip with its start and end, its length, its
  name and its origin (chapter number and title, EDL event number, or file and line). For
  timecode sources it MUST also show the original timecode. Skipped entries MUST be listed with a
  reason code.
- **FR-018**: The dry run's JSON MUST carry the same facts in a documented, versioned block that
  only adds to the existing output.
- **FR-019**: The desktop app MUST let the user cut a selected video by its chapters and import
  each new kind of cut list into the queue, accept timecode and frame numbers in its time fields,
  and show each imported clip's origin. For the same input it MUST produce the same clips as the
  CLI.

**Unchanged**

- **FR-020**: Clip lists, manifests, and every option of 001–005 MUST behave exactly as before
  when none of the new forms is used.

### Key Entities

- **Time reference**: how a time was written: seconds or clock time (as today), SMPTE timecode
  (drop-frame or not) or a frame number. It resolves to an exact time against one source's frame
  rate and start timecode.
- **Cut-list source**: where a set of clips came from: the video's chapters, a YouTube chapter
  text file, an EDL, a LosslessCut CSV, or a clip list (as today).
- **Cut-list entry**: one item of a source before it becomes a clip: its start, end (or "next
  start" or "end of video"), name and origin (chapter number, event number, or file and line).
  An entry is either resolved to a clip or skipped with a reason code.
- **Resolved clip**: the existing clip (start, end, name, options), with its origin attached so
  that the dry run, the results and the desktop app can show where it came from.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every source frame rate in the test matrix (23.976, 24, 25, 29.97 drop-frame and
  not, 30, 50, 59.94 drop-frame and not, 60, and a variable-frame-rate source), clips given by
  timecode or frame number start and end on exactly the requested frames in accurate and smart
  modes, and follow fast mode's existing keyframe rule in fast mode.
- **SC-002**: 100% of the drop-frame conversions in a table covering every minute boundary over
  24 hours, at 29.97 and 59.94 fps, give the frame the SMPTE standard defines, and every skipped
  frame number is refused.
- **SC-003**: A video with 20 chapters is cut into 20 correctly named clips with one command, and
  its dry run lists all 20 in under 5 seconds on a typical laptop.
- **SC-004**: 100% of malformed cut-list inputs in the parser tests (each format: bad times, wrong
  order, unknown fields, bad encodings, oversized files) are refused before anything is cut, each
  with the file and line or entry number.
- **SC-005**: Every existing time, clip-list and manifest test passes unchanged (no change in
  meaning for anything valid today).
- **SC-006**: For the same input, the CLI and the desktop app resolve the same clips (same starts,
  ends, names and order).
- **SC-007**: Owner check: an EDL exported from at least one real editor (DaVinci Resolve or
  Premiere) and a CSV exported from the current LosslessCut release import without changes, and
  every clip matches the editor's in and out points to the frame.

## Assumptions

- **Defaults:**
  - The end of a range stays exclusive, as for every rmedia end time today, including timecode
    and frame-number ends and EDL out points (which are exclusive in CMX3600).
  - Timecode in a file's start-timecode tag is honoured by default. A time earlier than the start
    timecode is an error, not a negative time.
  - A plain-text cut list stays a clip list unless the user names another kind (FR-011).
  - Chapter cutting includes every chapter unless the user selects some.
- **Scope:**
  - Import only: rmedia doesn't write chapters, EDLs or LosslessCut files in this feature.
  - Other formats in `research/01` §3.2 (SRT, VTT, CUE, Final Cut Pro or DaVinci XML, LosslessCut
    `.llc` projects) are out of scope; they can follow with the same entry model.
  - The desktop crop-path editor (a later 007), audio-only export and captions are out of scope.
  - Joining clips back together (an edited timeline) is out of scope: each entry is a separate
    output.
  - An EDL is applied to the one video the user names; matching events to several videos by reel
    or clip name is out of scope (FR-009).
- **Research:** `research/01-clipping-and-discovery.md` §2 (timecode and frame rules) and §3.2
  (YouTube chapters, EDL, LosslessCut). Items marked [verify] there (LosslessCut's exact columns;
  how editors write EDL clip names and frame-rate headers) are confirmed during planning.
- **Depends on:** 001 (time parsing, clip lists, manifests, naming), 004 (smart cut) and 005
  (`--fit`), all unchanged in behaviour.
- **Version:** 0.6.0 when done.
