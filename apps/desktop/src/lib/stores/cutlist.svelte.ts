// Feature 006 in the desktop: the Import cut list… and Cut by chapters… dialogs, and time fields
// that take timecode and frame numbers (resolved against the row's source by the core).
import type { ChapterRow } from "../bindings/ChapterRow";
import type { ResolvedField } from "../bindings/ResolvedField";
import { api, errorText, type CutImport } from "../api";
import type { TimeValue } from "../manifest";
import { baseName, fmt } from "../time";
import { app, toast } from "./app.svelte";
import { needsSource, selectionText, type ListKind } from "./cutlist";
import { merge, updateClip } from "./queue";

export interface ImportDialog {
  kind: ListKind;
  file: string | null;
  /** An EDL whose sources the videos don't name: the sources to choose from. */
  edlSources: string[];
  edlSource: string;
  busy: boolean;
  error: string | null;
}

export interface ChapterDialog {
  path: string;
  rows: ChapterRow[];
  ticked: number[];
  busy: boolean;
}

export const cuts = $state({
  importing: null as ImportDialog | null,
  chapters: null as ChapterDialog | null,
  /** Resolved time fields by `source \n text \n end`: the label shown under the field. */
  resolved: {} as Record<string, { seconds: number | null; label: string; error?: boolean }>,
});

/** The videos an import applies to: the selected source, else every video in the queue. */
function targets(): string[] {
  return app.selected ? [app.selected] : app.queue.videos.map((v) => v.input);
}

export function openImport() {
  if (!targets().length) return toast("Select a source first", "error");
  cuts.importing = { kind: "auto", file: null, edlSources: [], edlSource: "", busy: false, error: null };
}

export async function chooseImportFile() {
  const d = cuts.importing;
  if (!d) return;
  try {
    const [file] = await api.pickFiles("cutlist");
    if (file) Object.assign(d, { file, edlSources: [], edlSource: "", error: null });
  } catch (e) {
    d.error = errorText(e);
  }
}

/** Imports the chosen file with the chosen kind (and EDL source); asks for the source first when
 * the EDL names several and the videos match none. */
export async function runImport(): Promise<boolean> {
  const d = cuts.importing;
  if (!d?.file) return false;
  d.busy = true;
  d.error = null;
  try {
    const res = await api.loadCutList(d.file, d.kind, targets(), d.edlSource || undefined);
    if (!res.manifest) {
      d.edlSources = res.edl_sources ?? [];
      d.edlSource = d.edlSources[0] ?? "";
      return false;
    }
    applyImport(res, baseName(d.file));
    if (cuts.importing === d) cuts.importing = null;
    return true;
  } catch (e) {
    d.error = errorText(e);
    return false;
  } finally {
    d.busy = false;
  }
}

function applyImport(res: CutImport, what: string) {
  const m = res.manifest!;
  const n = m.videos.reduce((k, v) => k + v.clips.length, 0);
  app.queue = merge(app.queue, m);
  const skipped = res.cut_lists.reduce((k, c) => k + c.skipped.filter((s) => s.code !== "NOT_SELECTED").length, 0);
  const extra = [skipped ? `${skipped} skipped` : "", res.warnings.length ? `${res.warnings.length} warning(s): ${res.warnings[0]}` : ""]
    .filter(Boolean)
    .join(" · ");
  toast(`Imported ${n} clip${n === 1 ? "" : "s"} from ${what}${extra ? ` (${extra})` : ""}`);
}

export async function openChapters(path: string | null) {
  if (!path) return toast("Select a source first", "error");
  try {
    const rows = await api.chapters(path);
    if (!rows.length) return toast(`${baseName(path)} has no chapters`, "error");
    cuts.chapters = { path, rows, ticked: rows.map((r) => r.number), busy: false };
  } catch (e) {
    toast(errorText(e), "error");
  }
}

export function toggleChapter(n: number) {
  const d = cuts.chapters;
  if (!d) return;
  d.ticked = d.ticked.includes(n) ? d.ticked.filter((x) => x !== n) : [...d.ticked, n];
}

export async function cutChapters(): Promise<boolean> {
  const d = cuts.chapters;
  if (!d || !d.ticked.length) return false;
  d.busy = true;
  try {
    const res = await api.cutByChapters([d.path], selectionText(d.ticked, d.rows.length));
    applyImport(res, `the chapters of ${baseName(d.path)}`);
    if (cuts.chapters === d) cuts.chapters = null;
    return true;
  } catch (e) {
    toast(errorText(e), "error");
    return false;
  } finally {
    d.busy = false;
  }
}

/** The video's start timecode override, if the queue gives one. */
const tcOf = (source: string) => app.queue.videos.find((v) => v.input === source)?.start_timecode;
const key = (source: string, text: string, end: boolean) => `${source}\n${tcOf(source) ?? ""}\n${text}\n${end}`;
/** Values being resolved now: each is asked for once, however often the queue re-renders. */
const pending = new Set<string>();

function label(r: ResolvedField): string {
  if (r.to_end) return "";
  const at = r.length ? `+${fmt(r.seconds).replace(/^00:/, "")}` : fmt(r.seconds);
  return r.frame != null && !r.length ? `${at} · frame ${r.frame}` : at;
}

async function resolve(source: string, text: string, end: boolean): Promise<string | null> {
  const k = key(source, text, end);
  try {
    const r = await api.resolveTime(text, source, end, tcOf(source));
    cuts.resolved[k] = { seconds: r.seconds, label: label(r) };
    return null;
  } catch (e) {
    const error = errorText(e);
    // Kept, so a value the source refuses is shown and not asked for again.
    cuts.resolved[k] = { seconds: null, label: error, error: true };
    return error;
  }
}

/** The resolved clock time shown under a timecode or `Nf` field ("" for clock times), or why it
 * can't be resolved. */
export function resolvedLabel(source: string, v: TimeValue | undefined, end: boolean): string {
  return needsSource(v) ? (cuts.resolved[key(source, v, end)]?.label ?? "…") : "";
}

/** Whether the field's value can't be resolved against its source. */
export function resolveFailed(source: string, v: TimeValue | undefined, end: boolean): boolean {
  return needsSource(v) && !!cuts.resolved[key(source, v, end)]?.error;
}

/** Seconds of a time value: numbers as they are; timecode and `Nf` once resolved. */
export function secondsOf(source: string, v: TimeValue | undefined, end: boolean): number | null {
  if (typeof v === "number") return v;
  return needsSource(v) ? (cuts.resolved[key(source, v, end)]?.seconds ?? null) : null;
}

/** Resolves a timecode or `Nf` value against its source once (rows from a manifest). */
export async function ensureResolved(source: string, v: TimeValue | undefined, end: boolean) {
  if (!needsSource(v)) return;
  const k = key(source, v, end);
  if (k in cuts.resolved || pending.has(k)) return;
  pending.add(k);
  try {
    await resolve(source, v, end);
  } finally {
    pending.delete(k);
  }
}

/** Applies a start or end field's text to clip `i` of `source`. Clock times are stored as
 * seconds; timecode and frame numbers are kept as written (the core resolves them per source)
 * and the resolved time is shown. The clip is found again after the call, so a row moved or
 * removed meanwhile is never patched in its place. Returns the error to show, or null. */
export async function editTime(source: string, i: number, field: "start" | "end", text: string): Promise<string | null> {
  const clip = app.queue.videos.find((v) => v.input === source)?.clips[i];
  const t = text.trim() || (field === "end" ? "end" : "");
  let value: TimeValue;
  try {
    if (needsSource(t)) {
      const err = await resolve(source, t, field === "end");
      if (err) return err;
      value = t;
    } else {
      value = field === "start" ? await api.parseTime(t) : await api.parseEnd(t);
    }
  } catch (e) {
    return errorText(e);
  }
  const at = app.queue.videos.find((v) => v.input === source)?.clips.indexOf(clip!) ?? -1;
  if (!clip || at < 0) return "the clip changed while this was being read; enter it again";
  app.queue = updateClip(app.queue, source, at, { [field]: value });
  return null;
}
