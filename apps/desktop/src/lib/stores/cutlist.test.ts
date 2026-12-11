// T056 (006, US5): imported rows' labels, chapter selections and which time values the core
// resolves against the source.
import { describe, expect, it } from "vitest";
import type { ClipFrom } from "../bindings/ClipFrom";
import { needsSource, originLabel, selectionText, transitionLabel } from "./cutlist";
import { addClip, emptyQueue, merge, moveClip, updateClip } from "./queue";

const edl: ClipFrom = {
  kind: "edl_event",
  file: "/w/cuts.edl",
  line: 6,
  event: 2,
  reel: "TST",
  clip_name: "clip_B",
  transition: { kind: "dissolve", frames: 10 },
};

describe("imported rows", () => {
  it("label their origin and transition", () => {
    expect(originLabel({ kind: "chapter", number: 3, title: "Setup" })).toBe('chapter 3 "Setup"');
    expect(originLabel({ kind: "chapter", number: 7 })).toBe("chapter 7");
    expect(originLabel(edl)).toBe("cuts.edl event 002");
    expect(originLabel({ kind: "list_line", file: "C:\\w\\chapters.txt", line: 4, list_kind: "youtube" })).toBe("chapters.txt:4");
    expect(originLabel({ kind: "line", file: "/w/clips.txt", line: 2 })).toBe("clips.txt:2");
    expect(originLabel(undefined)).toBe("");
    expect(originLabel({ kind: "gui" })).toBe("");
    expect(transitionLabel(edl)).toBe("dissolve 10");
    expect(transitionLabel({ kind: "list_line", file: "/w/x.csv", line: 2, list_kind: "losslesscut", transition: { kind: "wipe", frames: 5 } })).toBe("wipe 5");
    expect(transitionLabel({ kind: "chapter", number: 1 })).toBe("");
  });

  it("edit and reorder like any other row, keeping where they came from", () => {
    const imported = { version: 1 as const, videos: [{ input: "/v/a.mov", clips: [
      { start: 1, end: 2, name: "one", from: edl },
      { start: 3, end: 4, name: "two", from: { kind: "chapter", number: 2 } as ClipFrom },
      { start: 5, end: 6 },
    ] }] };
    let q = merge(addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 1 }), imported);
    expect(q.videos[0]!.clips.length).toBe(4);
    q = updateClip(q, "/v/a.mov", 1, { start: 1.5, name: "renamed" });
    expect(q.videos[0]!.clips[1]).toEqual({ start: 1.5, end: 2, name: "renamed", from: edl });
    q = moveClip(q, "/v/a.mov", 1, 3);
    expect(q.videos[0]!.clips.map((c) => c.name)).toEqual([undefined, "two", undefined, "renamed"]);
    expect(q.videos[0]!.clips[3]!.from).toEqual(edl);
    // Out of range or in place: unchanged.
    expect(moveClip(q, "/v/a.mov", 0, 9)).toEqual(q);
    expect(moveClip(q, "/v/a.mov", 2, 2)).toEqual(q);
  });
});

describe("merging a manifest", () => {
  it("keeps a video's start_timecode", () => {
    const m = { version: 1 as const, videos: [{ input: "/v/a.mov", start_timecode: "01:00:00:00", clips: [{ start: "01:00:01:00", end: 2 }] }] };
    const q = merge(addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 1 }), m);
    expect(q.videos[0]!.start_timecode).toBe("01:00:00:00");
    expect(merge(q, { version: 1, videos: [{ input: "/v/a.mov", clips: [] }] }).videos[0]!.start_timecode).toBe("01:00:00:00");
  });
});

describe("chapter selections", () => {
  it("collapse ticked numbers into ranges; all ticked is every chapter", () => {
    expect(selectionText([5, 1, 2, 3], 6)).toBe("1-3,5");
    expect(selectionText([2, 4, 6], 6)).toBe("2,4,6");
    expect(selectionText([1, 2, 3], 3)).toBeNull();
    expect(selectionText([3], 5)).toBe("3");
  });
});

describe("time values", () => {
  it("are resolved against the source only for timecode and frame numbers", () => {
    for (const v of ["01:00:10:12", "00:01:00;02", "1:2:3;4", "250f", "+150f", "+00:00:02:00"]) expect(needsSource(v)).toBe(true);
    for (const v of [12.5, "1:30", "00:01:30.500", "end", "+2", "1m30s", undefined]) expect(needsSource(v)).toBe(false);
  });
});
