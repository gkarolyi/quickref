<script lang="ts">
  import type { Entry, ImportedDocument, SampleEntry } from './library';

  let { entries, current, imported, message, readingSize }: {
    entries: Entry[]; current?: Entry; imported?: ImportedDocument; message: string; readingSize: number;
  } = $props();
  const sample = $derived(entries.filter((entry): entry is SampleEntry => !entry.imported));
</script>

<main id="reader" class="reader" class:imported={current?.imported} style:--reading-scale={readingSize / 100} tabindex="-1" aria-label="Documentation reader">
  {#if current?.imported && imported}
    <header class="imported-heading">
      <h1>{current.name}</h1>
      <span class="doc-source">{current.source} {current.version}</span>
      <p title={imported.attribution}>{imported.attribution}</p>
    </header>
    <div class="imported-content">
      {#key current.id}
        <iframe sandbox="" referrerpolicy="no-referrer" title={`${current.name} — ${current.source} ${current.version}`} src={imported.url}></iframe>
      {/key}
    </div>
  {:else if current && !current.imported}
    {#key current.source}
      <article aria-label={`${current.source} ${current.version} reference`}>
        {#each sample as entry (entry.id)}
          <section class="doc-section" id={`doc-${entry.id}`} aria-labelledby={`heading-${entry.id}`} data-current={entry.id === current.id}>
            <header>
              <h2 id={`heading-${entry.id}`} aria-label={entry.name}><span>{entry.kind.toLowerCase()}</span> <strong>{entry.name}</strong></h2>
              <span class="doc-source">{entry.source} {entry.version}</span>
            </header>
            <pre class="signature"><code>{entry.signature}</code></pre>
            <p>{entry.summary}</p>
            {#if entry.example}
              <details>
                <summary>Example</summary>
                <pre><code>{entry.example}</code></pre>
              </details>
            {/if}
          </section>
        {/each}
      </article>
    {/key}
  {:else}
    <p class="reader-message" role="status">{message}</p>
  {/if}
</main>
