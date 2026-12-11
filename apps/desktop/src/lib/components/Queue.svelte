<script lang="ts">
  import type { AudioSel } from "../bindings/AudioSel";
  import type { Mode } from "../bindings/Mode";
  import type { PartialOptions } from "../bindings/PartialOptions";
  import { api, errorText } from "../api";
  import type { ClipEntry, TimeValue, VideoEntry } from "../manifest";
  import { app, infoFor, toast } from "../stores/app.svelte";
  import { audioSummary, clipCount, moveClip, removeClip, removeSource, runnable, setSourceOptions, toggleAudioTrack, updateClip } from "../stores/queue";
  import { originLabel, transitionLabel } from "../stores/cutlist";
  import { editTime as applyTime, ensureResolved, openImport, resolveFailed, resolvedLabel, secondsOf } from "../stores/cutlist.svelte";
  import { canRun, runManifest, runner } from "../stores/runner.svelte";
  import { isUpscale } from "../stores/upscale";
  import { effectiveMode } from "../stores/smart";
  import { fit, loadFitTargets } from "../stores/fit.svelte";
  import { fitLabel } from "../stores/fit";
  import { baseName, fmt } from "../time";

  let invalid = $state<Record<string, string>>({});

  const total = $derived(clipCount(app.queue));
  // Feature 005: the queue labels fitted clips with their target and cap.
  $effect(() => void loadFitTargets());
  const fitTargets = $derived(fit.targets?.targets ?? []);
  const unverified = (c: ClipEntry) => {
    const t = fitTargets.find((x) => x.id === (c.options?.fit?.target ?? "reddit-video"));
    return !!t && !t.verified;
  };

  // Timecode and frame numbers are shown with their resolved time (feature 006).
  $effect(() => {
    for (const v of app.queue.videos)
      for (const c of v.clips) {
        void ensureResolved(v.input, c.start, false);
        void ensureResolved(v.input, c.end, true);
        void ensureResolved(v.input, c.duration !== undefined ? `+${c.duration}` : undefined, true);
      }
  });

  function lengthOf(c: { start: TimeValue; end?: TimeValue; duration?: TimeValue }, input: string): string {
    const s = secondsOf(input, c.start, false);
    const endText = typeof c.end === "string" && c.end.startsWith("+") ? c.end : undefined;
    const e = secondsOf(input, c.end, true);
    const d =
      typeof c.duration === "number"
        ? c.duration
        : c.duration !== undefined
          ? secondsOf(input, `+${c.duration}`, true)
          : endText !== undefined
            ? e
            : e != null && s != null
              ? e - s
              : c.end === "end" || c.end === undefined
                ? (infoFor(input)?.duration ?? null) != null && s != null
                  ? (infoFor(input)!.duration as number) - s
                  : null
                : null;
    return d == null || d < 0 ? "" : d < 60 ? `${d.toFixed(1)} s` : fmt(d).replace(/^00:/, "");
  }

  function optionsSummary(v: VideoEntry): string {
    const mode =
      v.options?.mode === "accurate"
        ? "Frame-accurate"
        : v.options?.mode === "fast"
          ? "Fast"
          : v.options?.mode === "smart"
            ? v.options.smart_fallback === false ? "Smart only" : "Smart"
            : "Default mode";
    const audio = audioSummary(v.options?.audio);
    const subs = v.options?.subtitles === "none" ? "no subtitles" : "subtitles";
    return `${mode} · ${audio} · ${subs}`;
  }

  function show(v: TimeValue | undefined): string {
    if (v === undefined) return "";
    return typeof v === "number" ? fmt(v) : v;
  }

  // Rows' error marks are kept by position: moving or removing a row clears its video's marks
  // rather than leaving them on whichever row takes its place.
  function reorder(input: string, change: () => typeof app.queue) {
    app.queue = change();
    for (const k of Object.keys(invalid)) if (k.startsWith(`${input}#`)) delete invalid[k];
  }

  async function editTime(input: string, i: number, field: "start" | "end", text: string) {
    const key = `${input}#${i}#${field}`;
    const err = await applyTime(input, i, field, text);
    if (err) invalid[key] = err;
    else delete invalid[key];
  }

  function audioTracks(input: string) {
    return (infoFor(input)?.streams ?? []).filter((s) => s.kind === "audio");
  }

  function trackLabel(t: { language?: string; codec: string }, n: number): string {
    return `Track ${n + 1}${t.language ? ` (${t.language})` : ""} · ${t.codec}`;
  }

  function audioOptions(v: VideoEntry): { label: string; value: string }[] {
    const a = v.options?.audio;
    return [
      { label: "All audio", value: "all" },
      { label: "No audio", value: "none" },
      ...audioTracks(v.input).map((t, n) => ({ label: trackLabel(t, n), value: String(n + 1) })),
      // Several tracks (ticked below, or from a manifest): shown as they are, not as the first.
      ...(Array.isArray(a) && a.length > 1 ? [{ label: `Tracks ${a.join(", ")}`, value: "several" }] : []),
    ];
  }

  function audioValue(v: VideoEntry): string {
    const a = v.options?.audio;
    if (a === undefined) return "all";
    if (!Array.isArray(a)) return a;
    return a.length > 1 ? "several" : String(a[0]);
  }

  function ticked(v: VideoEntry, track: number): boolean {
    const a = v.options?.audio;
    return a === undefined || a === "all" || (Array.isArray(a) && a.includes(track));
  }

  function setOption(v: VideoEntry, patch: PartialOptions) {
    app.queue = setSourceOptions(app.queue, v.input, { ...v.options, ...patch });
  }

  function setAudio(v: VideoEntry, value: string) {
    if (value === "several") return;
    const audio: AudioSel | undefined = value === "all" ? undefined : value === "none" ? "none" : [Number(value)];
    setOption(v, { audio });
  }


  async function exportQueue() {
    try {
      const path = await api.pickSavePath("rmedia-queue.json");
      if (!path) return;
      await api.exportManifest(runnable(app.queue), path);
      toast(`Saved ${baseName(path)} — run it with: rmedia batch "${baseName(path)}"`);
    } catch (e) {
      toast(errorText(e), "error");
    }
  }

  function run() {
    void runManifest(runnable(app.queue));
  }

  /** Smart is chosen for this video (its own mode, or the default). */
  const isSmart = (v: VideoEntry) => effectiveMode(app.queue, app.settings?.defaults, v.input) === "smart";

  /** A clip's "Only smart (no fallback)" choice: its own, else the video's. */
  const smartOnly = (v: VideoEntry, c: ClipEntry) => (c.options?.smart_fallback ?? v.options?.smart_fallback) === false;

  function setClipSmartOnly(v: VideoEntry, i: number, c: ClipEntry, on: boolean) {
    // Matching the video's choice drops the clip's own, so the video's checkbox governs it again.
    const own = on === (v.options?.smart_fallback === false) ? undefined : !on;
    app.queue = updateClip(app.queue, v.input, i, { options: { ...c.options, smart_fallback: own } });
  }

  function upscaleLabel(c: ClipEntry): string {
    const u = c.options?.upscale;
    return u ? `${u.preset ?? "phone-fill"} · ${u.reframe ?? "smart"}` : "";
  }
</script>

<section class="queue">
  <header class="pane-head">
    <span class="section-title">Queue</span>
    <span class="faint">{total} job{total === 1 ? "" : "s"}</span>
    <span class="spacer"></span>
    <button class="ghost small" onclick={openImport} title="Apply a clip list, YouTube chapters, an EDL or a LosslessCut CSV to the selected source (or every queued video)">Import cut list…</button>
    <button class="ghost small" onclick={exportQueue} disabled={!total} title="Save as a manifest for `rmedia batch`">Export…</button>
  </header>

  <div class="list">
    {#each app.queue.videos as v (v.input)}
      <article class="card">
        <div class="card-head">
          <button class="ghost name" onclick={() => (app.selected = v.input)} title={v.input}>{baseName(v.input)}</button>
          <button class="icon ghost" aria-label="Remove {baseName(v.input)} from the queue" onclick={() => (app.queue = removeSource(app.queue, v.input))}>×</button>
        </div>
        <details class="opts-wrap">
          <summary class="faint">{optionsSummary(v)}</summary>
        <div class="opts">
          <select aria-label="Mode for {baseName(v.input)}" value={v.options?.mode ?? ""} onchange={(e) => setOption(v, { mode: (e.currentTarget.value || undefined) as Mode | undefined })}>
            <option value="">Default mode</option>
            <option value="fast">Fast (no re-encode)</option>
            <option value="accurate">Frame-accurate</option>
            <option value="smart">Smart (frame-exact, copies most of the video)</option>
          </select>
          {#if isSmart(v)}
            <label class="strict" title="Fail the clip instead of cutting it in accurate mode when smart cut is not possible">
              <input type="checkbox" checked={v.options?.smart_fallback === false} onchange={(e) => setOption(v, { smart_fallback: e.currentTarget.checked ? false : undefined })} />
              Only smart (no fallback)
            </label>
          {/if}
          <select aria-label="Audio for {baseName(v.input)}" value={audioValue(v)} onchange={(e) => setAudio(v, e.currentTarget.value)}>
            {#each audioOptions(v) as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
          </select>
          {#if audioTracks(v.input).length > 1}
            <fieldset class="tracks">
              <legend class="faint">Audio tracks</legend>
              {#each audioTracks(v.input) as t, n (n)}
                <label>
                  <input
                    type="checkbox"
                    checked={ticked(v, n + 1)}
                    onchange={() => setOption(v, { audio: toggleAudioTrack(v.options?.audio, n + 1, audioTracks(v.input).length) })}
                  />
                  {trackLabel(t, n)}
                </label>
              {/each}
            </fieldset>
          {/if}
          <select aria-label="Subtitles for {baseName(v.input)}" value={v.options?.subtitles ?? "all"} onchange={(e) => setOption(v, { subtitles: e.currentTarget.value === "none" ? "none" : undefined })}>
            <option value="all">Keep subtitles</option>
            <option value="none">No subtitles</option>
          </select>
        </div>
        </details>
        {#each v.clips as c, i (i)}
          <div class="row">
            <span class="tf">
              <input
                type="text"
                class="mono t"
                class:invalid={invalid[`${v.input}#${i}#start`]}
                title={invalid[`${v.input}#${i}#start`] ?? "Start: a time, timecode (01:00:10:12) or frame (250f)"}
                value={show(c.start)}
                onchange={(e) => editTime(v.input, i, "start", e.currentTarget.value)}
                aria-label="Start"
              />
              {#if resolvedLabel(v.input, c.start, false)}<span class="resolved mono faint" class:bad={resolveFailed(v.input, c.start, false)} title={resolvedLabel(v.input, c.start, false)} aria-label="Start resolves to">{resolvedLabel(v.input, c.start, false)}</span>{/if}
            </span>
            <span class="faint">→</span>
            <span class="tf">
              <input
                type="text"
                class="mono t"
                class:invalid={invalid[`${v.input}#${i}#end`]}
                title={invalid[`${v.input}#${i}#end`] ?? "End: a time, timecode, frame, +duration, or end"}
                value={c.duration !== undefined ? `+${c.duration}` : show(c.end ?? "end")}
                onchange={(e) => editTime(v.input, i, "end", e.currentTarget.value)}
                aria-label="End"
              />
              {#if resolvedLabel(v.input, c.duration !== undefined ? `+${c.duration}` : c.end, true)}<span class="resolved mono faint" class:bad={resolveFailed(v.input, c.duration !== undefined ? `+${c.duration}` : c.end, true)} aria-label="End resolves to">{resolvedLabel(v.input, c.duration !== undefined ? `+${c.duration}` : c.end, true)}</span>{/if}
            </span>
            <span class="len mono faint">{lengthOf(c, v.input)}</span>
            {#if isSmart(v) && !isUpscale(c) && !fitLabel(c.options?.fit, fitTargets)}
              <button
                class="pill smart"
                class:on={smartOnly(v, c)}
                aria-pressed={smartOnly(v, c)}
                title={smartOnly(v, c) ? "Only smart: fails instead of cutting in accurate mode (click to allow the fallback)" : "Smart, or accurate when smart cut is not possible (click for only smart)"}
                onclick={() => setClipSmartOnly(v, i, c, !smartOnly(v, c))}
              >{smartOnly(v, c) ? "Smart only" : "Smart"}</button>
            {/if}
            {#if isUpscale(c)}<span class="pill up" title="Upscaled for phones: {upscaleLabel(c)}" aria-label="Upscale: {upscaleLabel(c)}"><span aria-hidden="true">↑</span> {upscaleLabel(c)}</span>{/if}
            {#if fitLabel(c.options?.fit, fitTargets)}
              <span class="pill fit" title="Fitted to a size budget{unverified(c) ? ' (limits unverified)' : ''}" aria-label="Video target: {fitLabel(c.options?.fit, fitTargets)}">{fitLabel(c.options?.fit, fitTargets)}{unverified(c) ? " · unverified" : ""}</span>
            {/if}
            <input type="text" class="n" placeholder="name" value={c.name ?? ""} onchange={(e) => (app.queue = updateClip(app.queue, v.input, i, { name: e.currentTarget.value }))} aria-label="Clip name" />
            {#if v.clips.length > 1}
              <span class="move">
                <button class="icon ghost" aria-label="Move clip up" disabled={i === 0} onclick={() => reorder(v.input, () => moveClip(app.queue, v.input, i, i - 1))}>↑</button>
                <button class="icon ghost" aria-label="Move clip down" disabled={i === v.clips.length - 1} onclick={() => reorder(v.input, () => moveClip(app.queue, v.input, i, i + 1))}>↓</button>
              </span>
            {/if}
            <button class="icon ghost" aria-label="Remove clip" onclick={() => reorder(v.input, () => removeClip(app.queue, v.input, i))}>×</button>
            {#if originLabel(c.from) || transitionLabel(c.from)}
              <span class="origin faint" title="Imported from {originLabel(c.from)}">
                {originLabel(c.from)}
                {#if transitionLabel(c.from)}<span class="pill tr" title="The incoming side of an EDL {transitionLabel(c.from)} (frames); cut over its full range">{transitionLabel(c.from)}</span>{/if}
              </span>
            {/if}
          </div>
        {:else}
          <p class="faint hint">No clips yet — mark <kbd>I</kbd>/<kbd>O</kbd> in the player and press <kbd>↵</kbd>.</p>
        {/each}
      </article>
    {:else}
      <div class="empty">
        <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><rect x="3" y="5" width="18" height="14" rx="2" /><path d="M7 9h10M7 13h6" /></svg>
        <p>No clips queued</p>
        <p class="faint">Mark a range in the player and press <kbd>↵</kbd>, import a cut list, or cut a video by chapters.</p>
      </div>
    {/each}
  </div>

  {#if app.runIssues.length}
    <div class="issues" role="alert">
      <b>Fix these before running:</b>
      <ul>{#each app.runIssues as m, i (i)}<li>{m}</li>{/each}</ul>
    </div>
  {/if}

  <footer>
    <span class="faint">Output: {app.settings?.defaults.output_dir ?? "“clips” (and “upscaled”) next to each video"}</span>
    <button class="primary" disabled={!total || !canRun()} onclick={run}>
      {runner.busy ? "Running…" : `Run ${total} job${total === 1 ? "" : "s"}`}
    </button>
  </footer>
</section>

<style>
  .queue { display: flex; flex-direction: column; gap: var(--space-3); padding: var(--space-4); min-height: 0; height: 100%; }
  footer, .card-head, .row, .opts { display: flex; align-items: center; gap: var(--space-2); }
  .list { flex: 1; overflow: auto; display: flex; flex-direction: column; gap: var(--space-3); }
  .card { border: 1px solid var(--border); border-radius: var(--radius-m); padding: var(--space-2) var(--space-3) var(--space-3); display: flex; flex-direction: column; gap: var(--space-2); background: var(--surface); animation: rise 220ms var(--ease); }
  .opts-wrap summary { cursor: pointer; font-size: 12px; padding: 2px var(--space-1); border-radius: var(--radius-s); }
  .opts-wrap summary:hover { color: var(--text); }
  .opts-wrap[open] summary { margin-bottom: var(--space-2); }
  .row { flex-wrap: wrap; row-gap: 4px; }
  .len { font-size: 11.5px; min-width: 44px; }
  .pill.smart { font-size: 11px; cursor: pointer; }
  .pill.smart.on { color: var(--accent); background: var(--accent-soft); border-color: transparent; }
  .strict { display: inline-flex; align-items: center; gap: var(--space-1); font-size: 12px; flex-basis: 100%; }
  .pill.fit { font-size: 11px; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pill.up { font-size: 11px; color: var(--accent); background: var(--accent-soft); border-color: transparent; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .card-head { justify-content: space-between; }
  .name { font-weight: 650; padding: 0 var(--space-1); max-width: 280px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; display: block; text-align: left; }
  .opts select { flex: 1; min-width: 0; font-size: 12px; height: 28px; }
  .opts { flex-wrap: wrap; }
  .tracks { flex-basis: 100%; display: flex; flex-wrap: wrap; gap: var(--space-1) var(--space-3); border: 0; padding: 0; margin: 0; font-size: 12px; }
  .tracks legend { padding: 0; margin-right: var(--space-2); }
  .tracks label { display: inline-flex; align-items: center; gap: var(--space-1); }
  .t { width: 100px; font-size: 12.5px; }
  .tf { display: inline-flex; flex-direction: column; gap: 1px; }
  .resolved { font-size: 10.5px; padding-left: 4px; max-width: 220px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .resolved.bad { color: var(--danger); }
  .move { display: inline-flex; }
  .move .icon { width: 22px; }
  .origin { flex-basis: 100%; font-size: 11.5px; display: flex; align-items: center; gap: var(--space-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pill.tr { font-size: 10.5px; padding: 0 6px; color: var(--accent); background: var(--accent-soft); }
  .n { flex: 1 1 120px; min-width: 0; }
  .hint, .empty { margin: var(--space-1) 0; font-size: 12.5px; }
  .empty { display: flex; flex-direction: column; align-items: center; gap: 2px; text-align: center; padding: var(--space-5) var(--space-3); color: var(--text-2); }
  .empty p { margin: 0; }
  .empty svg { color: var(--text-3); margin-bottom: var(--space-2); }
  .issues { border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent); background: color-mix(in srgb, var(--danger) 8%, var(--surface)); border-radius: var(--radius-m); padding: var(--space-2) var(--space-3); font-size: 12.5px; user-select: text; }
  .issues ul { margin: var(--space-1) 0 0; padding-left: 18px; }
  footer { justify-content: space-between; }
  footer .faint { font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
