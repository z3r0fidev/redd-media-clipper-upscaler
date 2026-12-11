<script lang="ts">
  // Feature 006: **Import cut list…** (kind, file, EDL source) and **Cut by chapters…** (a check
  // box per chapter, all ticked). The work is in stores/cutlist.svelte.ts.
  import { baseName, fmt } from "../time";
  import { LIST_KINDS } from "../stores/cutlist";
  import { chooseImportFile, cutChapters, cuts, runImport, toggleChapter } from "../stores/cutlist.svelte";

  function close() {
    // Not while the import is under way: its result belongs to this dialog.
    if (cuts.importing?.busy || cuts.chapters?.busy) return;
    cuts.importing = null;
    cuts.chapters = null;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && (cuts.importing || cuts.chapters) && close()} />

{#if cuts.importing}
  {@const d = cuts.importing}
  <div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && close()}>
    <div class="dialog panel" role="dialog" aria-modal="true" aria-labelledby="import-title">
      <h2 id="import-title">Import cut list</h2>
      <p class="faint small">Each entry becomes a clip row you can edit, reorder or remove.</p>
      <label>Kind
        <select aria-label="Cut-list kind" bind:value={d.kind} onchange={() => { d.edlSources = []; d.edlSource = ""; }}>
          {#each LIST_KINDS as k (k.value)}<option value={k.value}>{k.label}</option>{/each}
        </select>
      </label>
      <p class="faint small">
        Auto recognises EDLs and LosslessCut CSV; YouTube chapters and LosslessCut frame numbers must be chosen.
      </p>
      <label>File
        <span class="row">
          <span class="file mono" title={d.file ?? ""}>{d.file ? baseName(d.file) : "none chosen"}</span>
          <button onclick={chooseImportFile}>Choose…</button>
        </span>
      </label>
      {#if d.edlSources.length}
        <label>EDL source
          <select aria-label="EDL source" bind:value={d.edlSource}>
            {#each d.edlSources as s (s)}<option value={s}>{s}</option>{/each}
          </select>
        </label>
        <p class="faint small">This EDL cuts several sources, and none is named like the video. Choose which one to cut.</p>
      {/if}
      {#if d.error}<p class="error small" role="alert">{d.error}</p>{/if}
      <footer>
        <button class="ghost" onclick={close}>Cancel</button>
        <button class="primary" disabled={!d.file || d.busy} onclick={runImport}>{d.busy ? "Importing…" : "Import"}</button>
      </footer>
    </div>
  </div>
{/if}

{#if cuts.chapters}
  {@const d = cuts.chapters}
  <div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && close()}>
    <div class="dialog panel" role="dialog" aria-modal="true" aria-labelledby="chapters-title">
      <h2 id="chapters-title">Cut {baseName(d.path)} by chapters</h2>
      <ul class="chapters" aria-label="Chapters">
        {#each d.rows as r (r.number)}
          <li>
            <label class="check">
              <input type="checkbox" checked={d.ticked.includes(r.number)} onchange={() => toggleChapter(r.number)} />
              <span class="num mono">{r.number}</span>
              <span class="title">{r.title ?? `Chapter ${String(r.number).padStart(2, "0")}`}</span>
              <span class="mono faint">{fmt(r.start)} → {fmt(r.end)}</span>
            </label>
          </li>
        {/each}
      </ul>
      <footer>
        <span class="faint small">{d.ticked.length} of {d.rows.length} chapters</span>
        <span class="spacer"></span>
        <button class="ghost" onclick={close}>Cancel</button>
        <button class="primary" disabled={!d.ticked.length || d.busy} onclick={cutChapters}>
          {d.busy ? "Adding…" : `Add ${d.ticked.length} clip${d.ticked.length === 1 ? "" : "s"}`}
        </button>
      </footer>
    </div>
  </div>
{/if}

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(8, 10, 16, 0.5); backdrop-filter: blur(6px); display: grid; place-items: center; z-index: 10; }
  .dialog { width: min(520px, 92vw); max-height: 88vh; overflow: auto; padding: var(--space-5); display: flex; flex-direction: column; gap: var(--space-3); animation: rise 180ms var(--ease); }
  h2 { margin: 0; font-size: 17px; }
  label { display: grid; grid-template-columns: 110px 1fr; align-items: center; gap: var(--space-3); color: var(--text-2); }
  .row { display: flex; align-items: center; gap: var(--space-2); min-width: 0; }
  .file { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12.5px; }
  .small { margin: 0; font-size: 12.5px; }
  .error { color: var(--danger); user-select: text; white-space: pre-wrap; }
  .chapters { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; max-height: 50vh; overflow: auto; }
  .check { display: flex; align-items: center; gap: var(--space-2); padding: var(--space-1) var(--space-2); border-radius: var(--radius-s); color: var(--text); }
  .check:hover { background: var(--surface-2); }
  .num { width: 2.5em; text-align: right; color: var(--text-2); font-size: 12px; }
  .title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .check .faint { font-size: 11.5px; }
  footer { display: flex; align-items: center; justify-content: flex-end; gap: var(--space-2); }
  .spacer { flex: 1; }
</style>
