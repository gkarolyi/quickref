<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import appIcon from '../assets/app-icon.svg';
  import Icon from './Icon.svelte';
  import Settings from './Settings.svelte';
  import Reader from './Reader.svelte';
  import SymbolOutline from './SymbolOutline.svelte';
  import { importSource, launchSymbol, readDocument, search, sourceKey, sources, watchLaunches, type Entry, type ImportedDocument, type LaunchRequest, type Source } from './library';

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
  let settingsDialog = $state<HTMLDialogElement>();
  let externalLaunch = $state<LaunchRequest>();
  let launchSequence = 0;
  let downloading = $state(false);
  let importPath = $state('');
  let importing = $state(false);
  let importError = $state('');
  let reading = $state<{ id: string; document: ImportedDocument }>();
  let readError = $state('');

  const page = $derived(history[position]);
  const sourceOptions = $derived.by(() => {
    if (!installed?.length) return [...new Set(library.map((entry) => entry.source))].map((name) => ({ id: name.toLowerCase(), name }));
    return [...new Map(installed.map(({ id, name }) => [id, { id, name }])).values()];
  });
  const scopedSource = $derived(scope ? sourceOptions.find(({ id }) => id === scope) ?? { id: scope, name: scope } : undefined);
  const matchingSources = $derived.by(() => {
    const term = query.trim().toLowerCase();
    if (scope || !term) return [];
    const exact = ({ id, name }: typeof sourceOptions[number]) => id === term || name.toLowerCase() === term;
    return sourceOptions.filter(({ id, name }) => id.startsWith(term) || name.toLowerCase().startsWith(term))
      .sort((a, b) => Number(exact(b)) - Number(exact(a))).slice(0, 6);
  });
  const choices = $derived([
    ...matchingSources.map((source) => ({ type: 'source' as const, id: `scope-${source.id}`, source })),
    ...results.map((entry) => ({ type: 'symbol' as const, id: `result-${entry.id}`, entry })),
  ]);
  const contentForPage = $derived(reading?.id === page?.id ? reading?.document : undefined);
  const symbols = $derived(page?.imported ? contentForPage?.outline ?? []
    : library.filter((entry) => entry.source === page?.source && entry.version === page.version));

  onMount(() => {
    let mounted = true;
    const find = () => { if (!importing && !downloading) openSymbolSearch(); };
    const back = () => { if (!settingsDialog?.open) moveHistory(-1); };
    const forward = () => { if (!settingsDialog?.open) moveHistory(1); };
    const resizeReader = (delta: number) => {
      if (page && !settingsDialog?.open) {
        readingSize = Math.min(160, Math.max(80, readingSize + delta));
      }
    };
    const larger = () => resizeReader(10);
    const smaller = () => resizeReader(-10);
    window.addEventListener('quickref-find', find);
    window.addEventListener('quickref-settings', openSettings);
    window.addEventListener('quickref-back', back);
    window.addEventListener('quickref-forward', forward);
    window.addEventListener('quickref-reader-larger', larger);
    window.addEventListener('quickref-reader-smaller', smaller);
    void watchLaunches((request) => { if (mounted) externalLaunch = request; }).catch(console.error);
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
      window.removeEventListener('quickref-settings', openSettings);
      window.removeEventListener('quickref-back', back);
      window.removeEventListener('quickref-forward', forward);
      window.removeEventListener('quickref-reader-larger', larger);
      window.removeEventListener('quickref-reader-smaller', smaller);
    };
  });

  $effect(() => {
    const request = externalLaunch;
    if (!request || installed === undefined || importing || downloading) return;
    externalLaunch = undefined;
    untrack(() => {
      const sequence = ++launchSequence;
      settingsDialog?.close();
      if (request.action === 'open') {
        void launchSymbol(request.id).then((entry) => {
          if (sequence !== launchSequence || externalLaunch) return;
          if (entry) {
            scope = '';
            query = '';
            open(entry);
          } else openSymbolSearch();
        }).catch(console.error);
      } else {
        scope = request.scope;
        query = request.query;
        focusSearch();
      }
    });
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
      settingsDialog?.close();
      if (addedEntries[0]) open(addedEntries.find((entry) => entry.version === added.version) ?? addedEntries[0]);
    } catch (error) {
      importError = String(error);
    } finally {
      importing = false;
    }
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
    if (!showSearch && !settingsDialog?.open) document.getElementById('reader')?.focus({ preventScroll: true });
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

  function openSettings() {
    if (settingsDialog && !settingsDialog.open) settingsDialog.showModal();
  }

  function openSymbolSearch() {
    if (settingsDialog?.open) settingsDialog.close();
    focusSearch(true);
  }

  function shortcuts(event: KeyboardEvent) {
    if (importing || downloading) return;
    const key = event.key.toLowerCase();
    if ((mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) && !event.altKey && !event.shiftKey && key === ',') {
      event.preventDefault();
      openSettings();
    } else if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && (key === 'l' || key === 'k')) {
      event.preventDefault();
      openSymbolSearch();
    } else if (!settingsDialog?.open && event.altKey && !event.metaKey && !event.ctrlKey && (key === 'arrowleft' || key === 'arrowright')) {
      event.preventDefault();
      moveHistory(key === 'arrowleft' ? -1 : 1);
    }
  }

  function applyScope(id: string) {
    scope = id;
    query = '';
    focusSearch();
  }

  function choose(choice: typeof choices[number]) {
    if (choice.type === 'source') applyScope(choice.source.id);
    else open(choice.entry);
  }

  function navigate(event: KeyboardEvent) {
    if (event.isComposing) return;
    const choice = showSearch ? choices[active] : undefined;
    if (event.key === 'Tab' && !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey && choice?.type === 'source') {
      event.preventDefault();
      applyScope(choice.source.id);
    } else if (event.key === 'Backspace' && scopedSource && query === '') {
      event.preventDefault();
      applyScope('');
    } else if (event.key === 'Escape') {
      event.preventDefault();
      showSearch = false;
      document.getElementById('reader')?.focus({ preventScroll: true });
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!showSearch) focusSearch();
      if (!choices.length) return;
      const step = event.key === 'ArrowDown' ? 1 : -1;
      active = Math.max(0, Math.min(choices.length - 1, active + step));
      document.getElementById(choices[active].id)?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter' && choice && (choice.type === 'source' || !pending)) {
      event.preventDefault();
      choose(choice);
    }
  }
</script>

<svelte:window onkeydown={shortcuts} />

<div class="shell">
  <header class="toolbar" class:unified-titlebar={mac} data-tauri-drag-region={mac ? '' : undefined} aria-label="QuickRef toolbar">
    <div class="toolbar-group tools-left" data-tauri-drag-region={mac ? '' : undefined}>
      {#if !mac}<img src={appIcon} alt="" width="28" height="28" class="app-logo" />{/if}
      <button type="button" class="tool" aria-label="Back" title="Back (Alt+←)" disabled={position <= 0} onclick={() => moveHistory(-1)}><Icon name="back" /></button>
      <button type="button" class="tool" aria-label="Forward" title="Forward (Alt+→)" disabled={position >= history.length - 1} onclick={() => moveHistory(1)}><Icon name="forward" /></button>
      <button type="button" class="tool home" aria-label="Home" title="Open the first symbol" disabled={!library.length} onclick={() => open(library[0])}><Icon name="home" /></button>
    </div>

    <div class="search-area">
      <div class="search-field">
        <Icon name="search" />
        {#if scopedSource}
          <button type="button" class="scope-chip" aria-label={`Clear ${scopedSource.name} scope`} title="Clear source scope"
            onmousedown={(event) => event.preventDefault()} onclick={() => { scope = ''; focusSearch(); }}>
            <span>{scopedSource.name}</span><Icon name="clear" />
          </button>
        {/if}
        <input type="text" spellcheck="false" autocorrect="off" autocapitalize="off" role="combobox" aria-label={scopedSource ? `Search symbols in ${scopedSource.name}` : 'Search symbols'} aria-keyshortcuts="Control+L Meta+L Control+K Meta+K" aria-controls={showSearch ? 'results' : undefined} aria-autocomplete="list" aria-expanded={showSearch} aria-activedescendant={showSearch ? choices[active]?.id : undefined} placeholder={scopedSource ? `Search ${scopedSource.name}…` : 'Search symbols or sources…'} bind:this={field} bind:value={query} oninput={() => { showSearch = true; pending = true; active = 0; }} onfocus={() => { showSearch = true; }} onblur={() => { showSearch = false; }} onkeydown={navigate} />
        <kbd aria-hidden="true">{mac ? '⌘L' : 'Ctrl L'}</kbd>
        {#if query}
          <button type="button" class="tool clear" aria-label="Clear search" title="Clear search" onmousedown={(event) => event.preventDefault()} onclick={() => { query = ''; focusSearch(); }}><Icon name="clear" /></button>
        {/if}
      </div>

      {#if showSearch}
        <div class="search-popover">
          <div id="results" role="listbox" aria-label="Search results" aria-busy={pending && !matchingSources.length}>
            {#each choices as choice, index (choice.id)}
              <button type="button" id={choice.id} class="search-result" role="option" tabindex="-1" aria-selected={index === active} onmousedown={(event) => event.preventDefault()} onclick={() => choose(choice)}>
                {#if choice.type === 'source'}
                  <span class="source-suggestion">Search {choice.source.name} only</span><small>Tab to scope</small>
                {:else}
                  <span class="symbol-name">{choice.entry.name}</span><small>{choice.entry.source} {choice.entry.version} · {choice.entry.kind}</small>
                {/if}
              </button>
            {/each}
          </div>
          {#if !choices.length}<p role="status">{pending ? 'Searching…' : searchMessage}</p>{/if}
        </div>
      {/if}
    </div>

    <div class="toolbar-group tools-right" data-tauri-drag-region={mac ? '' : undefined}>
      <button type="button" class="settings-button" aria-haspopup="dialog" aria-keyshortcuts={mac ? 'Meta+,' : 'Control+,'}
        title={mac ? 'Settings (⌘+,)' : 'Settings (Ctrl+,)'} onclick={openSettings}>Settings</button>
      <button type="button" class="tool" aria-label="Toggle symbol outline" aria-pressed={showOutline} title="Toggle symbol outline" onclick={() => { showOutline = !showOutline; }}><Icon name="outline" /></button>
    </div>
  </header>

  <div class="workspace" class:wide={!showOutline || !page}>
    {#if showOutline && page}<SymbolOutline entries={symbols} current={page.id} onopen={open} />{/if}
    <Reader entries={symbols} current={page} imported={contentForPage} {readingSize} message={libraryMessage} error={readError} />
  </div>
</div>

<Settings bind:dialog={settingsDialog} bind:downloading {importing} {importForm} sources={installed} onopen={open} oninstalled={recordDownload} />

{#snippet importForm(close: () => void)}
  <form onsubmit={install}>
    <h3 id="import-title">Import documentation</h3>
    <p>Enter a Dash .docset or QuickRef pack directory, or a .zip, .tgz, or .tar.gz archive.</p>
    <label for="import-path">Documentation path</label>
    <input id="import-path" bind:value={importPath} readonly={importing} required />
    {#if importError}<p class="import-error" role="alert">{importError}</p>{/if}
    <div class="dialog-actions">
      <button type="button" disabled={importing} onclick={close}>Close</button>
      <button type="submit" disabled={importing || !importPath.trim()}>{importing ? 'Importing…' : 'Import'}</button>
    </div>
  </form>
{/snippet}
