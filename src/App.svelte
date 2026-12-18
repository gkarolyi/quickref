<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import DiscoverDocsets from './DiscoverDocsets.svelte';
  import InstalledSources from './InstalledSources.svelte';
  import Reader from './Reader.svelte';
  import SymbolOutline from './SymbolOutline.svelte';
  import { importSource, readDocument, search, sourceKey, sources, type Entry, type ImportedDocument, type Source } from './library';

  const mac = navigator.userAgent.includes('Macintosh');
  let library = $state<Entry[]>([]);
  let history = $state<Entry[]>([]);
  let position = $state(-1);
  let showOutline = $state(true);
  let readingSize = $state(100);
  let libraryMessage = $state('Loading the documentation library…');
  let query = $state('');
  let scope = $state('');
  let showSearch = $state(false);
  let results = $state<Entry[]>([]);
  let active = $state(0);
  let pending = $state(false);
  let searchMessage = $state('');
  let field: HTMLInputElement;
  let installed = $state<Source[] | null>();
  let sourcesDialog = $state<HTMLDialogElement>();
  let selectedSourceKey = $state('');
  let discovering = $state(false);
  let importDialog: HTMLDialogElement;
  let pathField: HTMLInputElement;
  let importPath = $state('');
  let importing = $state(false);
  let importError = $state('');
  let reading = $state<{ id: string; document: ImportedDocument }>();
  let readError = $state('');

  const page = $derived(history[position]);
  const sourceOptions = $derived.by(() => {
    if (!installed?.length) return [...new Set(library.map((entry) => entry.source))].map((name) => ({ id: name.toLowerCase(), label: name }));
    const labels = new Map<string, string>();
    for (const { id, name, version } of installed) {
      const existing = labels.get(id);
      labels.set(id, existing ? `${existing}, ${version}` : `${name} ${version}`);
    }
    return [...labels].map(([id, label]) => ({ id, label }));
  });
  const contentForPage = $derived(reading?.id === page?.id ? reading?.document : undefined);
  const symbols = $derived(page?.imported ? contentForPage?.outline ?? []
    : library.filter((entry) => entry.source === page?.source && entry.version === page.version));

  onMount(() => {
    let mounted = true;
    const find = () => { if (!importDialog.open && !discovering) openSymbolSearch(); };
    const back = () => { if (!importDialog.open && !sourcesDialog?.open && !discovering) moveHistory(-1); };
    const forward = () => { if (!importDialog.open && !sourcesDialog?.open && !discovering) moveHistory(1); };
    const resizeReader = (delta: number) => {
      if (page && !importDialog.open && !sourcesDialog?.open && !discovering) {
        readingSize = Math.min(160, Math.max(80, readingSize + delta));
      }
    };
    const larger = () => resizeReader(10);
    const smaller = () => resizeReader(-10);
    window.addEventListener('quickref-find', find);
    window.addEventListener('quickref-back', back);
    window.addEventListener('quickref-forward', forward);
    window.addEventListener('quickref-reader-larger', larger);
    window.addEventListener('quickref-reader-smaller', smaller);
    Promise.all([search(''), sources()]).then(([entries, installedSources]) => {
      if (!mounted) return;
      library = entries;
      installed = installedSources;
      libraryMessage = 'No documentation is available. Import a local pack to get started.';
      if (position < 0 && entries[0]) {
        history = [entries[0]];
        position = 0;
        void reveal(entries[0]);
      }
    }).catch(() => {
      if (mounted) {
        installed = null;
        libraryMessage = 'Could not load the documentation library.';
      }
    });
    return () => {
      mounted = false;
      window.removeEventListener('quickref-find', find);
      window.removeEventListener('quickref-back', back);
      window.removeEventListener('quickref-forward', forward);
      window.removeEventListener('quickref-reader-larger', larger);
      window.removeEventListener('quickref-reader-smaller', smaller);
    };
  });

  $effect(() => {
    if (!showSearch) return;
    const term = query.trim();
    const selected = scope;
    let current = true;
    pending = true;
    results = [];
    active = 0;
    searchMessage = '';
    search(term, selected).then((entries) => {
      if (!current) return;
      results = entries.slice(0, 40);
      searchMessage = 'No matching symbols.';
    }).catch(() => {
      if (current) searchMessage = 'Could not search the library.';
    }).finally(() => {
      if (current) pending = false;
    });
    return () => { current = false; };
  });

  $effect(() => {
    const entry = page;
    readError = '';
    if (!entry?.imported) return;
    let current = true;
    readDocument(entry.id).then(async (content) => {
      if (!current) return;
      reading = { id: entry.id, document: content };
      await tick();
      if (current) document.querySelector('#outline [aria-current="location"]')?.scrollIntoView({ block: 'nearest' });
    }).catch((error: unknown) => {
      if (current) readError = `Could not open ${entry.name}: ${String(error)}`;
    });
    return () => { current = false; };
  });

  function showImport() {
    importError = '';
    importDialog.showModal();
    pathField.focus();
  }

  async function install(event: SubmitEvent) {
    event.preventDefault();
    if (importing || !importPath.trim()) return;
    importing = true;
    importError = '';
    try {
      const added = await importSource(importPath);
      const [allSources, entries, addedEntries] = await Promise.all([sources(), search(''), search('', added.id)]);
      installed = allSources;
      library = entries;
      if (!page?.imported) { history = []; position = -1; }
      scope = '';
      query = '';
      importPath = '';
      importDialog.close();
      if (addedEntries[0]) open(addedEntries.find((entry) => entry.version === added.version) ?? addedEntries[0]);
    } catch (error) {
      importError = String(error);
    } finally {
      importing = false;
    }
  }

  function showDiscovery() {
    sourcesDialog?.close();
    discovering = true;
  }

  async function returnToSources(source?: Source) {
    if (source) selectedSourceKey = sourceKey(source);
    discovering = false;
    await tick();
    sourcesDialog?.showModal();
  }

  function recordDownload(source: Source) {
    const combined = (installed ?? []).filter((entry) => sourceKey(entry) !== sourceKey(source));
    installed = [...combined, source].sort((left, right) => left.name.localeCompare(right.name));
    void search('').then((entries) => {
      library = entries;
      if (page && !page.imported) {
        history = [];
        position = -1;
        libraryMessage = 'Search for a symbol or browse your installed sources.';
      }
    }).catch(() => {});
  }

  function focusSearch(select = false) {
    field.focus();
    showSearch = true;
    if (select) field.select();
  }

  async function reveal(entry: Entry) {
    showSearch = false;
    await tick();
    document.getElementById('reader')?.focus({ preventScroll: true });
    document.getElementById(`doc-${entry.id}`)?.scrollIntoView({ block: 'start' });
    document.querySelector('#outline [aria-current="location"]')?.scrollIntoView({ block: 'nearest' });
  }

  function open(entry: Entry) {
    if (page?.id !== entry.id) {
      history = [...history.slice(0, position + 1), entry];
      position = history.length - 1;
    }
    void reveal(entry);
  }

  function moveHistory(step: number) {
    const next = history[position + step];
    if (next) {
      position += step;
      void reveal(next);
    }
  }

  function openSymbolSearch() {
    if (sourcesDialog?.open) sourcesDialog.close();
    focusSearch(true);
  }

  function shortcuts(event: KeyboardEvent) {
    if (importDialog?.open || discovering) return;
    const key = event.key.toLowerCase();
    if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && (key === 'l' || key === 'k')) {
      event.preventDefault();
      openSymbolSearch();
    } else if (!sourcesDialog?.open && event.altKey && !event.metaKey && !event.ctrlKey && (key === 'arrowleft' || key === 'arrowright')) {
      event.preventDefault();
      moveHistory(key === 'arrowleft' ? -1 : 1);
    }
  }

  function navigate(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      showSearch = false;
      document.getElementById('reader')?.focus({ preventScroll: true });
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!showSearch) focusSearch();
      if (!results.length) return;
      const step = event.key === 'ArrowDown' ? 1 : -1;
      active = Math.max(0, Math.min(results.length - 1, active + step));
      document.getElementById(`result-${results[active].id}`)?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter' && showSearch && !pending && results[active]) {
      event.preventDefault();
      open(results[active]);
    }
  }
</script>

<svelte:window onkeydown={shortcuts} />

<div class="shell">
  <header class="toolbar" aria-label="QuickRef toolbar">
    <div class="toolbar-group">
      <button type="button" class="tool" aria-label="Back" title="Back (Alt+←)" disabled={position <= 0} onclick={() => moveHistory(-1)}><Icon name="back" /></button>
      <button type="button" class="tool" aria-label="Forward" title="Forward (Alt+→)" disabled={position >= history.length - 1} onclick={() => moveHistory(1)}><Icon name="forward" /></button>
      <button type="button" class="tool home" aria-label="Home" title="Open the first symbol" disabled={!library.length} onclick={() => open(library[0])}><Icon name="home" /></button>
    </div>

    <div class="search-area">
      <div class="search-field">
        <Icon name="search" />
        <select aria-label="Documentation source" bind:value={scope} onchange={() => focusSearch()}>
          <option value="">All sources</option>
          {#each sourceOptions as source (source.id)}<option value={source.id}>{source.label}</option>{/each}
        </select>
        <input type="text" spellcheck="false" autocorrect="off" autocapitalize="off" role="combobox" aria-label="Search symbols" aria-keyshortcuts="Control+L Meta+L Control+K Meta+K" aria-controls={showSearch ? 'results' : undefined} aria-autocomplete="list" aria-expanded={showSearch} aria-activedescendant={showSearch && results[active] ? `result-${results[active].id}` : undefined} placeholder="Search documentation…" bind:this={field} bind:value={query} oninput={() => { showSearch = true; pending = true; }} onfocus={() => { showSearch = true; }} onblur={() => { showSearch = false; }} onkeydown={navigate} />
        <kbd aria-hidden="true">{mac ? '⌘L' : 'Ctrl L'}</kbd>
        {#if query}
          <button type="button" class="tool clear" aria-label="Clear search" title="Clear search" onmousedown={(event) => event.preventDefault()} onclick={() => { query = ''; focusSearch(); }}><Icon name="clear" /></button>
        {/if}
      </div>

      {#if showSearch}
        <div class="search-popover">
          <div id="results" role="listbox" aria-label="Search results" aria-busy={pending}>
            {#each results as entry, index (entry.id)}
              <button type="button" id={`result-${entry.id}`} class="search-result" role="option" tabindex="-1" aria-selected={index === active} onmousedown={(event) => event.preventDefault()} onclick={() => open(entry)}>
                <span class="symbol-name">{entry.name}</span><small>{entry.source} {entry.version} · {entry.kind}</small>
              </button>
            {/each}
          </div>
          {#if !results.length}<p role="status">{pending ? 'Searching…' : searchMessage}</p>{/if}
        </div>
      {/if}
    </div>

    <div class="toolbar-group tools-right">
      <button type="button" class="sources-button" aria-label="Installed Sources" aria-haspopup="dialog" onclick={() => sourcesDialog?.showModal()}>Sources</button>
      <button type="button" class="import-button" onclick={showImport}>Import…</button>
      <button type="button" class="tool" aria-label="Toggle symbol outline" aria-pressed={showOutline} title="Toggle symbol outline" onclick={() => { showOutline = !showOutline; }}><Icon name="outline" /></button>
    </div>
  </header>

  <div class="workspace" class:wide={!showOutline || !page}>
    {#if showOutline && page}<SymbolOutline entries={symbols} current={page.id} onopen={open} />{/if}
    <Reader entries={symbols} current={page} imported={contentForPage} {readingSize} message={page?.imported ? (readError || 'Loading documentation…') : libraryMessage} />
  </div>
</div>

<InstalledSources bind:dialog={sourcesDialog} bind:selectedKey={selectedSourceKey} sources={installed} onopen={open} ondiscover={showDiscovery} />
{#if discovering}
  <DiscoverDocsets onback={() => void returnToSources()} oninstalled={recordDownload} onbrowse={(source) => void returnToSources(source)} />
{/if}

<dialog bind:this={importDialog} aria-labelledby="import-title" oncancel={(event) => { if (importing) event.preventDefault(); }}>
  <form onsubmit={install}>
    <h2 id="import-title">Import documentation</h2>
    <p>Enter a Dash .docset or QuickRef pack directory, or a .zip, .tgz, or .tar.gz archive.</p>
    <label for="import-path">Documentation path</label>
    <input id="import-path" bind:this={pathField} bind:value={importPath} readonly={importing} required />
    {#if importError}<p class="import-error" role="alert">{importError}</p>{/if}
    <div class="dialog-actions">
      <button type="button" disabled={importing} onclick={() => importDialog.close()}>Cancel</button>
      <button type="submit" disabled={importing || !importPath.trim()}>{importing ? 'Importing…' : 'Import'}</button>
    </div>
  </form>
</dialog>
