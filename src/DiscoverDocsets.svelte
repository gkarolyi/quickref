<script lang="ts">
  import { onMount } from 'svelte';
  import { docsetCatalog, docsetVersions, downloadDocset, type Docset, type DocsetVersion, type InstallProgress, type Provider, type Source } from './library';

  let { onback, oninstalled, onbrowse }: {
    onback: () => void;
    oninstalled: (source: Source) => void;
    onbrowse: (source: Source) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let filter: HTMLInputElement;
  let provider = $state<Provider>('devdocs');
  let query = $state('');
  let catalog = $state<Docset[]>([]);
  let loading = $state(true);
  let catalogError = $state('');
  let selected = $state<Docset>();
  let versions = $state<DocsetVersion[]>([]);
  let version = $state('');
  let versionsLoading = $state(false);
  let versionsError = $state('');
  let progress = $state<InstallProgress>();
  const downloading = $derived(progress !== undefined);
  let downloadError = $state('');
  let downloaded = $state<Record<string, Source>>({});
  let catalogRequest = 0;
  let versionsRequest = 0;

  const matches = $derived.by(() => {
    const term = query.trim().toLowerCase();
    const families = new Map<string, Docset>();
    for (const docset of catalog) {
      if (!`${docset.name} ${docset.id} ${docset.version}`.toLowerCase().includes(term)) continue;
      const key = provider === 'devdocs' ? docset.name : docset.id;
      if (!families.has(key)) families.set(key, docset);
    }
    return [...families.values()].sort((left, right) => left.name.localeCompare(right.name));
  });
  const detail = $derived(provider === 'devdocs' ? catalog.find((set) => set.id === version) ?? selected : selected);
  const selectionKey = $derived(selected && JSON.stringify([provider, selected.id, version]));
  const installed = $derived(selectionKey ? downloaded[selectionKey] : undefined);
  const transfer = $derived(progress?.stage === 'downloading' ? progress : undefined);
  const stage = $derived.by(() => {
    switch (progress?.stage) {
      case 'preparing': return 'Preparing download…';
      case 'downloading': return `Downloading ${{ archive: 'archive', pages: 'pages', symbol_index: 'symbol index' }[progress.part]}…`;
      case 'extracting': return provider === 'dash' ? 'Extracting archive…' : 'Preparing documentation files…';
      case 'installing': return 'Installing documentation files…';
      case 'indexing': return 'Indexing symbols…';
      default: return '';
    }
  });

  function byteSize(bytes: number) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KiB`;
    return `${(bytes / 1024 ** 2).toFixed(1)} MiB`;
  }

  onMount(() => {
    dialog.showModal();
    filter.focus();
    void loadCatalog();
  });

  async function loadCatalog(refresh = false) {
    const request = ++catalogRequest;
    ++versionsRequest;
    selected = undefined;
    catalog = [];
    loading = true;
    catalogError = '';
    try {
      const entries = await docsetCatalog(provider, refresh);
      if (request === catalogRequest) catalog = entries;
    } catch (error) {
      if (request === catalogRequest) catalogError = String(error);
    } finally {
      if (request === catalogRequest) loading = false;
    }
  }

  async function select(docset: Docset) {
    const request = ++versionsRequest;
    selected = docset;
    version = provider === 'devdocs' ? docset.id : '';
    versions = [];
    versionsError = '';
    downloadError = '';
    // DevDocs already includes every version in its catalog. Dash serves version history separately.
    if (provider === 'devdocs') {
      versions = catalog.filter((entry) => entry.name === docset.name).map(({ id, version: label }) => ({ id, label }));
      versionsLoading = false;
      return;
    }
    versionsLoading = true;
    try {
      const entries = await docsetVersions(docset);
      if (request === versionsRequest) {
        versions = entries;
        version = entries[0]?.id ?? '';
      }
    } catch (error) {
      if (request === versionsRequest) versionsError = String(error);
    } finally {
      if (request === versionsRequest) versionsLoading = false;
    }
  }

  async function install() {
    if (!selected || !selectionKey || downloading || installed) return;
    const key = selectionKey;
    progress = { stage: 'preparing' };
    downloadError = '';
    let active = true;
    try {
      const source = await downloadDocset(selected, version, (event) => { if (active) progress = event; });
      downloaded[key] = source;
      oninstalled(source);
    } catch (error) {
      downloadError = String(error);
    } finally {
      active = false;
      progress = undefined;
    }
  }
</script>

<dialog id="discover-docsets" bind:this={dialog} aria-labelledby="discover-title" onclose={onback}
  oncancel={(event) => { if (downloading) event.preventDefault(); }}>
  <header>
    <p class="eyebrow">QuickRef library</p>
    <h2 id="discover-title">Discover docsets</h2>
    <p>Download documentation to search and read offline.</p>
  </header>

  <div class="filters">
    <label for="docset-filter">Find a docset
      <input id="docset-filter" type="search" placeholder="e.g. Rails, Go, PostgreSQL" bind:this={filter} bind:value={query} disabled={downloading}
        onkeydown={(event) => { if (event.key === 'Escape') { event.preventDefault(); dialog.close(); } }} />
    </label>
    <label for="docset-provider">Catalog
      <select id="docset-provider" value={provider} disabled={downloading}
        onchange={(event) => { provider = event.currentTarget.value as Provider; void loadCatalog(); }}>
        <option value="devdocs">DevDocs</option>
        <option value="dash">Dash / Zeal</option>
      </select>
    </label>
    <button class="refresh" type="button" onclick={() => void loadCatalog(true)} disabled={loading || downloading}>Refresh</button>
  </div>

  <div class="catalog">
    <section aria-labelledby="catalog-heading">
      <h3 id="catalog-heading">Available docsets</h3>
      {#if loading}
        <p role="status">Loading catalog…</p>
      {:else if catalogError}
        <p class="failure" role="alert">Could not load the catalog. {catalogError}</p>
      {:else if !matches.length}
        <p role="status">No matching docsets.</p>
      {:else}
        <ul class="catalog-list" aria-label="Available docsets">
          {#each matches as docset (docset.id)}
            <li><button type="button" class="search-result" aria-pressed={selected?.id === docset.id}
              disabled={downloading} onclick={() => void select(docset)}>
              <span class="symbol-name">{docset.name}</span><small>{docset.version}</small>
            </button></li>
          {/each}
        </ul>
        <p class="count">{matches.length} {matches.length === 1 ? 'docset' : 'docsets'}</p>
      {/if}
    </section>

    <section class="detail" aria-label="Docset details">
      {#if selected}
        <h3>{selected.name}</h3>
        <label for="docset-version">Version
          <select id="docset-version" bind:value={version} disabled={downloading || versionsLoading || !versions.length}
            onchange={() => { downloadError = ''; }}>
            {#each versions as choice (choice.id)}<option value={choice.id}>{choice.label}</option>{/each}
          </select>
        </label>
        {#if versionsLoading}<p role="status">Checking available versions…</p>{/if}
        {#if versionsError}<p class="failure" role="alert">{versionsError}</p>{/if}
        {#if detail?.size}<p>Catalog size: {(detail.size / (1024 * 1024)).toFixed(1)} MiB</p>{/if}
        {#if detail?.attribution}<p class="attribution">{detail.attribution}</p>{/if}
        {#if installed}
          <p class="success" role="status">Installed: {installed.name} {installed.version}</p>
          <button type="button" class="primary" onclick={() => onbrowse(installed)}>Browse installed symbols</button>
        {:else}
          <button type="button" class="primary" disabled={downloading || versionsLoading || !version}
            onclick={() => void install()}>{downloading ? 'Installing…' : 'Download & install'}</button>
          {#if progress}
            <div class="install-progress" data-stage={progress.stage}>
              <p id="install-stage" role="status">{stage}</p>
              {#if transfer?.total}
                <progress aria-labelledby="install-stage" aria-describedby="install-bytes" max={transfer.total} value={transfer.received}></progress>
              {:else}
                <progress aria-labelledby="install-stage"></progress>
              {/if}
              {#if transfer && (transfer.total || transfer.received)}
                <p id="install-bytes">{byteSize(transfer.received)}{transfer.total ? ` / ${byteSize(transfer.total)}` : ' received'}</p>
              {/if}
            </div>
          {/if}
          {#if downloadError}<p class="failure" role="alert">{downloadError}</p>{/if}
        {/if}
      {:else}
        <h3>Docset details</h3>
        <p>Choose a docset to see versions and download it.</p>
      {/if}
    </section>
  </div>

  <div class="dialog-actions">
    <button type="button" disabled={downloading} onclick={() => dialog.close()}>Back to Sources</button>
  </div>
</dialog>

<style>
  dialog { width: min(760px, 94vw); max-height: 90vh; overflow: auto; }
  header p { margin: 5px 0; }
  header .eyebrow { color: var(--accent); font-size: 11px; letter-spacing: .13em; font-weight: 700; text-transform: uppercase; }
  h2 { font-size: 23px; margin-bottom: 5px; }
  h3 { margin: 0 0 9px; font-size: 15px; }
  .filters { display: grid; grid-template-columns: 1fr auto auto; align-items: end; gap: 9px; margin: 17px 0; }
  label { display: block; font-size: 12px; font-weight: 600; }
  input, select { display: block; min-width: 0; width: 100%; height: 38px; margin: 5px 0 0; padding: 7px 9px; border: 1px solid var(--line); border-radius: 5px; background: var(--reader); }
  .catalog { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr); gap: 15px; }
  .catalog-list { height: min(31vh, 260px); overflow: auto; margin: 0; padding: 0; list-style: none; border: 1px solid var(--line); border-radius: 6px; background: var(--reader); }
  .catalog-list button[aria-pressed='true'] { background: var(--selection); }
  .count { font-size: 12px; margin: 6px 0 0; }
  .detail { align-self: start; min-height: 135px; padding: 13px; background: var(--reader); border: 1px solid var(--line); border-radius: 6px; overflow-wrap: anywhere; }
  .detail p { margin: 9px 0; }
  .install-progress progress { display: block; width: 100%; height: 12px; accent-color: var(--accent); }
  #install-bytes { font: 12px var(--mono); }
  .attribution { max-height: 75px; overflow: auto; font-size: 12px; }
  .detail .success { font-weight: 600; color: var(--accent); }
  .failure { color: #ffb4aa; }
  button:not(.search-result) { padding: 7px 10px; border: 1px solid var(--line); border-radius: 5px; background: var(--surface); }
  .refresh { height: 38px; }
  button:not(:disabled):hover { background: var(--selection); }
  button.primary { margin-top: 9px; background: var(--selection); border-color: var(--accent); }
  button.primary:not(:disabled):hover { filter: brightness(1.25); }
  button:disabled { opacity: .55; }
  .dialog-actions { margin-top: 15px; }
  @media (max-width: 560px) {
    .filters { grid-template-columns: 1fr auto; }
    .filters label:first-child { grid-column: 1 / -1; }
    .catalog { grid-template-columns: 1fr; }
    .catalog-list { height: 22vh; }
  }
</style>
