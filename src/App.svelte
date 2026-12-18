<script lang="ts">
  import { search, type Entry } from './library';

  const searchShortcut = navigator.userAgent.includes('Macintosh') ? '⌘ K' : 'Ctrl K';
  let query = $state('');
  let results = $state<Entry[]>([]);
  let active = $state(0);
  let page = $state<Entry>();
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let field: HTMLInputElement;

  $effect(() => {
    const input = query;
    let current = true;
    search(input).then((entries) => {
      if (!current) return;
      results = entries;
      active = 0;
      page ??= entries[0];
      status = 'ready';
    }).catch(() => {
      if (!current) return;
      results = [];
      status = 'error';
    });
    return () => { current = false; };
  });

  function shortcuts(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      field.focus();
      field.select();
    }
  }

  function navigate(event: KeyboardEvent) {
    if (!results.length) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const step = event.key === 'ArrowDown' ? 1 : -1;
      active = Math.max(0, Math.min(results.length - 1, active + step));
      document.getElementById(results[active].id)?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter') {
      event.preventDefault();
      page = results[active];
    }
  }
</script>

<svelte:window onkeydown={shortcuts} />

<div class="shell">
  <aside aria-label="Library">
    <header class="brand">
      <div class="mark" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none"><circle cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/></svg></div>
      <div><strong>QuickRef</strong><small>OFFLINE REFERENCE</small></div>
    </header>

    <label class="search">
      <svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="10.5" cy="10.5" r="5.5"/><path d="m15 15 4 4"/></svg>
      <input type="text" role="combobox" aria-label="Search symbols" aria-keyshortcuts="Control+K Meta+K" aria-controls="results" aria-autocomplete="list" aria-expanded={results.length > 0} aria-activedescendant={results[active]?.id} placeholder="Search symbols…" bind:this={field} bind:value={query} onkeydown={navigate} />
      <kbd class="search-shortcut" aria-hidden="true">{searchShortcut}</kbd>
    </label>

    <div class="result-heading"><span>SYMBOLS</span><span>{results.length}</span></div>
    <div class="results" id="results" role="listbox" aria-label="Symbols">
      {#each results as entry, index (entry.id)}
        <button id={entry.id} role="option" aria-selected={index === active} onclick={() => { active = index; page = entry; }}>
          <span class="symbol" class:method={entry.kind === 'Method'} aria-hidden="true">{entry.kind === 'Method' ? 'm' : 'ƒ'}</span>
          <span class="entry"><strong>{entry.name}</strong><small>{entry.source} {entry.version} · {entry.kind}</small></span>
        </button>
      {:else}
        <p class="empty">{status === 'error' ? 'Could not load the library.' : status === 'loading' ? 'Loading library…' : 'No matching symbols.'}</p>
      {/each}
    </div>

    <footer class="rail-footer"><span class="offline-dot"></span> Sample library <span class="keys">↑ ↓ <kbd>↵</kbd></span></footer>
  </aside>

  <main>
    {#if page}
      <div class="crumb"><span>{page.source} {page.version}</span><span class="slash">/</span>{page.kind}</div>
      <article>
        <div class="eyebrow">{page.kind}</div>
        <h1>{page.name}</h1>
        <p class="lede">{page.summary}</p>
        <section aria-label="Signature">
          <h2>Signature</h2>
          <pre class="signature"><code>{page.signature}</code></pre>
        </section>
        <section aria-label="Example">
          <h2>Example</h2>
          <pre><code>{page.example}</code></pre>
        </section>
      </article>
    {:else}
      <article><h1>QuickRef</h1><p class="lede">{status === 'error' ? 'The sample library could not be loaded.' : 'Loading the sample library…'}</p></article>
    {/if}
  </main>
</div>
