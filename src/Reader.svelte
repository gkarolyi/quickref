<script lang="ts">
  import type { Entry } from './library';

  let { entries, current, message }: { entries: Entry[]; current?: Entry; message: string } = $props();
</script>

<main id="reader" class="reader" tabindex="-1" aria-label="Documentation reader">
  {#if current}
    {#key current.source}
      <article aria-label={`${current.source} ${current.version} reference`}>
        {#each entries as entry (entry.id)}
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
    <p class="reader-message">{message}</p>
  {/if}
</main>
