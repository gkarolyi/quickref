<script lang="ts">
  import { browseSource, sourceKey, type BrowsePage, type InstalledEntry, type Source } from './library';

  let { selectedKey = $bindable(''), sources, onopen }: {
    selectedKey?: string; sources: Source[] | null | undefined;
    onopen: (entry: InstalledEntry) => void;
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

  function select(key: string) {
    selectedKey = key;
    pagination = { key, page: 0 };
  }
</script>

<section id="installed-sources" aria-label="Installed sources">
  {#if sources === undefined}
    <p role="status">Loading installed sources…</p>
  {:else if sources === null}
    <p role="alert">Could not load installed sources.</p>
  {:else if sources.length === 0}
    <p>No sources installed. Use Discover to download a docset, or Import… to add local documentation.</p>
  {:else}
    <div class="installed-table">
      <table aria-label="Installed docsets">
        <thead><tr><th scope="col">Docset</th><th scope="col">Version</th><th scope="col">Source ID</th><th scope="col">Symbols</th></tr></thead>
        <tbody>
          {#each sources as source (sourceKey(source))}
            {@const key = sourceKey(source)}
            <tr class:selected={key === selectedKey}>
              <th scope="row">{source.name}</th>
              <td>{source.version}</td>
              <td>{source.id}</td>
              <td><button type="button" data-source-key={key} aria-pressed={key === selectedKey}
                aria-label={`Browse ${source.name} ${source.version} (${source.id})`} onclick={() => select(key)}>Browse</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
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
            <button type="button" class="search-result" onclick={() => onopen(entry)}>
              <span class="symbol-name">{entry.name}</span><small>{entry.kind}</small>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</section>

<style>
  p { margin: 8px 0; }
  .installed-table { max-height: 32vh; overflow: auto; border: 1px solid var(--line); border-radius: 5px; }
  table { width: 100%; border-collapse: collapse; text-align: left; background: var(--reader); }
  thead { position: sticky; top: 0; background: var(--surface); }
  th, td { padding: 7px 10px; border-bottom: 1px solid var(--line); }
  tbody tr:last-child > * { border-bottom: 0; }
  td { color: var(--muted); }
  tr.selected { background: var(--selection); }
  td button { padding: 3px 8px; border: 1px solid var(--line); border-radius: 4px; background: var(--surface); }
  td button[aria-pressed='true'], td button:hover { border-color: var(--accent); background: var(--selection); }
  h3 { margin: 12px 0 6px; font-size: 14px; }
  .browse-pages { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 6px; color: var(--muted); }
  .browse-pages button { padding: 3px 8px; border: 1px solid #55585c; border-radius: 4px; background: var(--surface); }
  .browse-pages button:not(:disabled):hover { background: var(--selection); }
  .browse-pages button:disabled { opacity: .45; }
  .browse-symbols { max-height: min(38vh, 295px); overflow: auto; margin: 0; padding: 0; list-style: none; border: 1px solid var(--line); border-radius: 5px; background: var(--reader); }
</style>
