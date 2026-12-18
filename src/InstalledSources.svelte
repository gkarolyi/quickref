<script lang="ts">
  import { browseSource, sourceKey, type BrowsePage, type InstalledEntry, type Source } from './library';

  let { dialog = $bindable(), selectedKey = $bindable(''), sources, onopen, ondiscover }: {
    dialog?: HTMLDialogElement; selectedKey?: string; sources: Source[] | null | undefined;
    onopen: (entry: InstalledEntry) => void; ondiscover: () => void;
  } = $props();

  const selected = $derived(sources?.find((source) => sourceKey(source) === selectedKey));
  let pagination = $state({ key: '', page: 0 });
  const page = $derived(pagination.key === selectedKey ? pagination.page : 0);
  let result = $state<BrowsePage>();
  let error = $state('');
  let symbolHeading = $state<HTMLHeadingElement>();

  $effect(() => {
    const source = selected;
    const index = page;
    result = undefined;
    error = '';
    if (!source) return;

    let current = true;
    browseSource(source, index).then((loaded) => {
      if (current) result = loaded;
    }).catch(() => {
      if (current) error = 'Could not load symbols for this version.';
    });
    return () => { current = false; };
  });

  function turnPage(step: number) {
    pagination = { key: selectedKey, page: page + step };
    symbolHeading?.focus();
  }
</script>

<dialog bind:this={dialog} id="installed-sources" aria-labelledby="installed-sources-title">
  <h2 id="installed-sources-title">Installed Sources</h2>
  {#if sources === undefined}
    <p role="status">Loading installed sources…</p>
  {:else if sources === null}
    <p role="alert">Could not load installed sources.</p>
  {:else if sources.length === 0}
    <p>No sources installed. Discover docsets to download, or use Import… to add local documentation.</p>
  {:else}
    <label for="installed-version">Source and version</label>
    <select id="installed-version" bind:value={selectedKey} onchange={() => { pagination = { key: selectedKey, page: 0 }; }}>
      <option value="">Choose an installed source…</option>
      {#each sources as source (sourceKey(source))}
        <option value={sourceKey(source)}>{source.name} — {source.version} ({source.id})</option>
      {/each}
    </select>
  {/if}

  {#if selected}
    <h3 tabindex="-1" bind:this={symbolHeading}>Indexed symbols</h3>
    {#if page > 0 || result?.has_more}
      <div class="browse-pages" aria-label="Symbol pages" role="group">
        <button type="button" onclick={() => turnPage(-1)} disabled={page === 0 || (!result && !error)}>Previous page</button>
        <span role="status">Page {page + 1}</span>
        <button type="button" onclick={() => turnPage(1)} disabled={!result?.has_more}>Next page</button>
      </div>
    {/if}
    {#if error}
      <p role="alert">{error}</p>
    {:else if !result}
      <p role="status">Loading symbols…</p>
    {:else if !result.entries.length}
      <p role="status">No indexed symbols in this version.</p>
    {:else}
      <ul class="browse-symbols" aria-label="Indexed symbols">
        {#each result.entries as entry (entry.id)}
          <li>
            <button type="button" class="search-result" onclick={() => { dialog?.close(); onopen(entry); }}>
              <span class="symbol-name">{entry.name}</span><small>{entry.kind}</small>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  <div class="dialog-actions">
    <button type="button" onclick={ondiscover}>Discover docsets…</button>
    <button type="button" onclick={() => dialog?.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog { width: min(540px, 90vw); }
  label { display: block; margin-top: 14px; }
  select { width: 100%; margin: 5px 0 0; padding: 6px; border: 1px solid #55585c; border-radius: 4px; background: var(--reader); }
  h3 { margin: 12px 0 6px; font-size: 14px; }
  .browse-pages { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 6px; color: var(--muted); }
  .browse-pages button { padding: 3px 8px; border: 1px solid #55585c; border-radius: 4px; background: var(--surface); }
  .browse-pages button:not(:disabled):hover { background: var(--selection); }
  .browse-pages button:disabled { opacity: .45; }
  .browse-symbols { max-height: min(38vh, 295px); overflow: auto; margin: 0; padding: 0; list-style: none; border: 1px solid var(--line); border-radius: 5px; background: var(--reader); }
  .dialog-actions { margin-top: 14px; }
</style>
