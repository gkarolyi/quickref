<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import Reader from './Reader.svelte';
  import SymbolOutline from './SymbolOutline.svelte';
  import { search, type Entry } from './library';

  const mac = navigator.userAgent.includes('Macintosh');
  let library = $state<Entry[]>([]);
  let history = $state<Entry[]>([]);
  let position = $state(-1);
  let showOutline = $state(true);
  let libraryMessage = $state('Loading the sample library…');
  let query = $state('');
  let scope = $state('');
  let showSearch = $state(false);
  let results = $state<Entry[]>([]);
  let active = $state(0);
  let pending = $state(false);
  let searchMessage = $state('');
  let field: HTMLInputElement;

  const page = $derived(history[position]);
  const sources = $derived([...new Set(library.map((entry) => entry.source))]);
  const symbols = $derived(library.filter((entry) => entry.source === page?.source && entry.version === page.version));

  onMount(() => {
    let mounted = true;
    search('').then((entries) => {
      if (!mounted) return;
      library = entries;
      libraryMessage = 'The sample library is empty.';
      if (position < 0 && entries[0]) {
        history = [entries[0]];
        position = 0;
      }
    }).catch(() => {
      if (mounted) libraryMessage = 'Could not load the sample library.';
    });
    return () => { mounted = false; };
  });

  $effect(() => {
    if (!showSearch) return;
    const term = query.trim();
    const request = scope ? `${scope}:${term}` : term;
    let current = true;
    pending = true;
    results = [];
    active = 0;
    searchMessage = '';
    search(request).then((entries) => {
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

  function shortcuts(event: KeyboardEvent) {
    const key = event.key.toLowerCase();
    if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && (key === 'l' || key === 'k')) {
      event.preventDefault();
      focusSearch(true);
    } else if (event.altKey && !event.metaKey && !event.ctrlKey && (key === 'arrowleft' || key === 'arrowright')) {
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
          {#each sources as source (source)}<option value={source}>{source}</option>{/each}
        </select>
        <input type="text" role="combobox" aria-label="Search symbols" aria-keyshortcuts="Control+L Meta+L Control+K Meta+K" aria-controls={showSearch ? 'results' : undefined} aria-autocomplete="list" aria-expanded={showSearch} aria-activedescendant={showSearch && results[active] ? `result-${results[active].id}` : undefined} placeholder="Search documentation…" bind:this={field} bind:value={query} oninput={() => { showSearch = true; pending = true; }} onfocus={() => { showSearch = true; }} onblur={() => { showSearch = false; }} onkeydown={navigate} />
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
                <span class="symbol-name">{entry.name}</span><small>{entry.source} · {entry.kind}</small>
              </button>
            {/each}
          </div>
          {#if !results.length}<p role="status">{pending ? 'Searching…' : searchMessage}</p>{/if}
        </div>
      {/if}
    </div>

    <div class="toolbar-group tools-right">
      <span class="library-label">Sample library</span>
      <button type="button" class="tool" aria-label="Toggle symbol outline" aria-pressed={showOutline} title="Toggle symbol outline" onclick={() => { showOutline = !showOutline; }}><Icon name="outline" /></button>
    </div>
  </header>

  <div class="workspace" class:wide={!showOutline || !page}>
    {#if showOutline && page}<SymbolOutline entries={symbols} current={page.id} onopen={open} />{/if}
    <Reader entries={symbols} current={page} message={libraryMessage} />
  </div>
</div>
