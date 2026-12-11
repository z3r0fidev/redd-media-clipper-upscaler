// The queue is a v1 batch manifest (contracts/manifest.schema.json): the same document the CLI's
// `rmedia batch` runs, so "Export" is lossless and CLI/app results are identical.
import type { ClipFrom } from "./bindings/ClipFrom";
import type { PartialOptions } from "./bindings/PartialOptions";

export type TimeValue = number | string;

export interface ClipEntry {
  start: TimeValue;
  end?: TimeValue;
  duration?: TimeValue;
  name?: string;
  options?: PartialOptions;
  /** Where an imported clip came from (a chapter, an EDL event, a list line): kept as it is. */
  from?: ClipFrom;
}

export interface VideoEntry {
  input: string;
  /** The video's start timecode override (`01:00:00:00`, `none`): timecode is read against it. */
  start_timecode?: string;
  options?: PartialOptions;
  clips: ClipEntry[];
}

export interface Manifest {
  version: 1;
  defaults?: PartialOptions;
  videos: VideoEntry[];
}
