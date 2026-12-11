// Cut lists and chapters in the queue (feature 006): labels for imported rows, the import kinds
// and chapter selections. Pure, unit-tested; the dialogs' state is in cutlist.svelte.ts.
import type { ClipFrom } from "../bindings/ClipFrom";
import type { TimeValue } from "../manifest";
import { baseName } from "../time";

/** The kinds **Import cut list…** offers (`--list-kind`). */
export const LIST_KINDS = [
  { value: "auto", label: "Auto" },
  { value: "clips", label: "Clip list" },
  { value: "youtube", label: "YouTube chapters" },
  { value: "edl", label: "EDL" },
  { value: "losslesscut", label: "LosslessCut CSV" },
  { value: "losslesscut-frames", label: "LosslessCut CSV (frames)" },
] as const;

export type ListKind = (typeof LIST_KINDS)[number]["value"];

/** Where an imported row came from: `chapter 3 "Setup"`, `cuts.edl event 002`, `chapters.txt:4`. */
export function originLabel(from: ClipFrom | undefined | null): string {
  if (!from) return "";
  switch (from.kind) {
    case "chapter":
      return from.title ? `chapter ${from.number} "${from.title}"` : `chapter ${from.number}`;
    case "edl_event":
      return `${baseName(from.file)} event ${String(from.event).padStart(3, "0")}`;
    case "list_line":
    case "line":
      return `${baseName(from.file)}:${from.line}`;
    case "json_path":
      return `${baseName(from.file)}:${from.path}`;
    default:
      return "";
  }
}

/** The EDL transition an imported row is the incoming side of: `dissolve 10` (frames). */
export function transitionLabel(from: ClipFrom | undefined | null): string {
  const t = from?.transition;
  return t ? `${t.kind} ${t.frames}` : "";
}

/** Ticked chapter numbers as a selection: [1, 2, 3, 5] → "1-3,5"; every one ticked → null (all). */
export function selectionText(ticked: number[], total: number): string | null {
  const n = [...new Set(ticked)].sort((a, b) => a - b);
  if (n.length === total) return null;
  const parts: string[] = [];
  for (let i = 0; i < n.length; ) {
    let j = i;
    while (j + 1 < n.length && n[j + 1] === n[j]! + 1) j++;
    parts.push(i === j ? String(n[i]) : `${n[i]}-${n[j]}`);
    i = j + 1;
  }
  return parts.join(",");
}

/**
 * A time value the core resolves against the source (timecode, `Nf`, `+Nf`), not a clock time:
 * shown with its resolved time underneath. Numbers, `end` and clock text are not.
 */
export function needsSource(v: TimeValue | undefined): v is string {
  return typeof v === "string" && (/^\+?\d+f$/i.test(v.trim()) || /^\+?\d{1,2}:\d{1,2}:\d{1,2}[:;]\d{1,3}$/.test(v.trim()));
}
