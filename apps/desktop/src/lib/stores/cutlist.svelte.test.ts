// T056 (006, US5): the import dialog sends the chosen kind (and asks for an EDL source when the
// core says so), Cut by chapters sends the ticked chapters, and time fields keep timecode as
// written while showing the time it resolves to.
import { beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  loadCutList: [] as unknown[][],
  cutByChapters: [] as unknown[][],
  resolveTime: [] as unknown[][],
  edlAsk: true,
}));

const imported = (name: string) => ({
  manifest: { version: 1, videos: [{ input: "/v/a.mov", clips: [{ start: 1, end: 2, name, from: { kind: "chapter", number: 1 } }] }] },
  cut_lists: [{ source: "/v/a.mov", kind: "edl", vfr: false, clips: 1, skipped: [{ origin: { kind: "gui" }, code: "EDL_AUDIO_ONLY", message: "audio only" }] }],
  warnings: [],
});

vi.mock("../api", () => ({
  errorText: (e: unknown) => String(e),
  api: {
    pickFiles: async () => ["/w/cuts.edl"],
    loadCutList: async (...args: unknown[]) => {
      calls.loadCutList.push(args);
      if (calls.edlAsk && args[3] === undefined) return { manifest: null, cut_lists: [], warnings: [], edl_sources: ["clip_A", "clip_B"] };
      return imported("from list");
    },
    chapters: async () => [
      { number: 1, start: 0, end: 2, title: "Intro" },
      { number: 2, start: 2, end: 4 },
      { number: 3, start: 4, end: 6, title: "End" },
    ],
    cutByChapters: async (...args: unknown[]) => {
      calls.cutByChapters.push(args);
      return imported("Intro");
    },
    resolveTime: async (text: string, path: string, end: boolean, tc?: string) => {
      calls.resolveTime.push(tc === undefined ? [text, path, end] : [text, path, end, tc]);
      await new Promise((r) => setTimeout(r, 5));
      if (text === "99:00:00:99") throw "frame 99 doesn't exist at 25 fps";
      return text.startsWith("+")
        ? { seconds: 1, frame: 25, written: text, length: true, to_end: false }
        : { seconds: 10.48, frame: 262, written: text, length: false, to_end: false };
    },
    parseTime: async (t: string) => Number(t),
    parseEnd: async (t: string) => (t === "end" ? "end" : Number(t)),
  },
}));

const { app } = await import("./app.svelte");
const cl = await import("./cutlist.svelte");
const { emptyQueue, addClip, moveClip } = await import("./queue");

beforeEach(() => {
  calls.loadCutList = [];
  calls.cutByChapters = [];
  calls.resolveTime = [];
  calls.edlAsk = true;
  app.queue = emptyQueue();
  app.selected = "/v/a.mov";
  cl.cuts.importing = null;
  cl.cuts.chapters = null;
  cl.cuts.resolved = {};
});

describe("Import cut list…", () => {
  it("sends the chosen kind and file, asks for the EDL source, then imports", async () => {
    cl.openImport();
    cl.cuts.importing!.kind = "edl";
    await cl.chooseImportFile();
    expect(await cl.runImport()).toBe(false);
    expect(calls.loadCutList[0]).toEqual(["/w/cuts.edl", "edl", ["/v/a.mov"], undefined]);
    expect(cl.cuts.importing!.edlSources).toEqual(["clip_A", "clip_B"]);
    cl.cuts.importing!.edlSource = "clip_B";
    expect(await cl.runImport()).toBe(true);
    expect(calls.loadCutList[1]).toEqual(["/w/cuts.edl", "edl", ["/v/a.mov"], "clip_B"]);
    expect(cl.cuts.importing).toBeNull();
    expect(app.queue.videos[0]!.clips[0]!.from).toEqual({ kind: "chapter", number: 1 });
    expect(app.toast?.text).toContain("1 skipped");
  });

  it("applies to every queued video when none is selected", async () => {
    calls.edlAsk = false;
    app.selected = null;
    app.queue = addClip(addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 1 }), "/v/b.mov", { start: 0, end: 1 });
    cl.openImport();
    cl.cuts.importing!.kind = "youtube";
    await cl.chooseImportFile();
    await cl.runImport();
    expect(calls.loadCutList[0]![1]).toBe("youtube");
    expect(calls.loadCutList[0]![2]).toEqual(["/v/a.mov", "/v/b.mov"]);
  });
});

describe("Cut by chapters…", () => {
  it("lists every chapter ticked and sends the selection", async () => {
    await cl.openChapters("/v/a.mov");
    expect(cl.cuts.chapters!.ticked).toEqual([1, 2, 3]);
    cl.toggleChapter(2);
    expect(await cl.cutChapters()).toBe(true);
    expect(calls.cutByChapters[0]).toEqual([["/v/a.mov"], "1,3"]);
    expect(app.queue.videos[0]!.clips[0]!.name).toBe("Intro");
  });

  it("sends no selection when every chapter is ticked", async () => {
    await cl.openChapters("/v/a.mov");
    await cl.cutChapters();
    expect(calls.cutByChapters[0]).toEqual([["/v/a.mov"], null]);
  });
});

describe("time fields", () => {
  it("keep timecode as written and show the resolved time", async () => {
    app.queue = addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 5 });
    expect(await cl.editTime("/v/a.mov", 0, "start", "00:00:10:12")).toBeNull();
    expect(app.queue.videos[0]!.clips[0]!.start).toBe("00:00:10:12");
    expect(calls.resolveTime[0]).toEqual(["00:00:10:12", "/v/a.mov", false]);
    expect(cl.resolvedLabel("/v/a.mov", "00:00:10:12", false)).toBe("00:00:10.480 · frame 262");
    expect(cl.secondsOf("/v/a.mov", "00:00:10:12", false)).toBe(10.48);
    expect(await cl.editTime("/v/a.mov", 0, "end", "+25f")).toBeNull();
    expect(app.queue.videos[0]!.clips[0]!.end).toBe("+25f");
    expect(cl.resolvedLabel("/v/a.mov", "+25f", true)).toBe("+00:01.000");
  });

  it("store clock times as seconds without asking the source", async () => {
    app.queue = addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 5 });
    expect(await cl.editTime("/v/a.mov", 0, "start", "3")).toBeNull();
    expect(app.queue.videos[0]!.clips[0]!.start).toBe(3);
    expect(calls.resolveTime).toEqual([]);
    expect(cl.resolvedLabel("/v/a.mov", 3, false)).toBe("");
  });

  it("report what the source refuses, leaving the row as it was", async () => {
    app.queue = addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 5 });
    expect(await cl.editTime("/v/a.mov", 0, "start", "99:00:00:99")).toContain("doesn't exist");
    expect(app.queue.videos[0]!.clips[0]!.start).toBe(0);
  });

  it("resolve rows loaded with timecode once, even while a request is under way", async () => {
    await Promise.all([cl.ensureResolved("/v/a.mov", "250f", false), cl.ensureResolved("/v/a.mov", "250f", false)]);
    await cl.ensureResolved("/v/a.mov", "250f", false);
    await cl.ensureResolved("/v/a.mov", 4, false);
    expect(calls.resolveTime.length).toBe(1);
  });

  it("show why a value can't be resolved, and don't ask again", async () => {
    await cl.ensureResolved("/v/a.mov", "99:00:00:99", false);
    await cl.ensureResolved("/v/a.mov", "99:00:00:99", false);
    expect(calls.resolveTime.length).toBe(1);
    expect(cl.resolveFailed("/v/a.mov", "99:00:00:99", false)).toBe(true);
    expect(cl.resolvedLabel("/v/a.mov", "99:00:00:99", false)).toContain("doesn't exist");
  });

  it("read timecode against the video's start_timecode", async () => {
    app.queue = { version: 1, videos: [{ input: "/v/a.mov", start_timecode: "01:00:00:00", clips: [{ start: 0, end: 5 }] }] };
    await cl.editTime("/v/a.mov", 0, "start", "01:00:10:12");
    expect(calls.resolveTime[0]).toEqual(["01:00:10:12", "/v/a.mov", false, "01:00:00:00"]);
  });

  it("land on the edited clip even if the rows moved meanwhile", async () => {
    app.queue = addClip(addClip(emptyQueue(), "/v/a.mov", { start: 0, end: 5, name: "x" }), "/v/a.mov", { start: 6, end: 9, name: "y" });
    const edit = cl.editTime("/v/a.mov", 0, "start", "00:00:10:12");
    app.queue = moveClip(app.queue, "/v/a.mov", 0, 1);
    expect(await edit).toBeNull();
    expect(app.queue.videos[0]!.clips.map((c) => [c.name, c.start])).toEqual([["y", 6], ["x", "00:00:10:12"]]);
  });
});
