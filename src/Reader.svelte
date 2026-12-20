<script lang="ts">
  import type { Entry, ImportedDocument, SampleEntry } from './library';

  let { entries, current, imported, message, error, readingSize }: {
    entries: Entry[]; current?: Entry; imported?: ImportedDocument; message: string; error: string; readingSize: number;
  } = $props();
  const sample = $derived(entries.filter((entry): entry is SampleEntry => !entry.imported));

  type Frame = { entry: Entry; document: ImportedDocument };
  let visible = $state.raw<Frame>();
  const incoming = $derived(current?.imported && imported && current.id !== visible?.entry.id
    ? { entry: current, document: imported } : undefined);
  const frames = $derived([visible, incoming].filter((frame): frame is Frame => frame !== undefined));

  $effect(() => {
    if (!current?.imported || error) visible = undefined;
  });

  function showWhenPainted(frame: Frame) {
    // Keep the previous opaque frame on screen while WebKit loads and lays
    // out the replacement. Never reveal the new frame's initial blank page.
    requestAnimationFrame(() => requestAnimationFrame(() => {
      if (incoming === frame) visible = frame;
    }));
  }
</script>

<main id="reader" class="reader" class:imported={current?.imported} style:--reading-scale={readingSize / 100} tabindex="-1" aria-label="Documentation reader">
  {#if current?.imported && (frames.length || !error)}
    {#if visible}
      <header class="imported-heading">
        <h1>{visible.entry.name}</h1>
        <span class="doc-source">{visible.entry.source} {visible.entry.version}</span>
        <p title={visible.document.attribution}>{visible.document.attribution}</p>
      </header>
    {:else}
      <p class="reader-message" role="status">Loading documentation…</p>
    {/if}
    <div class="imported-content" aria-busy={visible?.entry.id !== current.id}>
      {#each frames as frame (frame.entry.id)}
        <iframe sandbox="" referrerpolicy="no-referrer" inert={frame !== visible} class:staging={frame !== visible}
          title={`${frame.entry.name} — ${frame.entry.source} ${frame.entry.version}`} src={frame.document.url}
          onload={() => showWhenPainted(frame)}></iframe>
      {/each}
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
    <p class="reader-message" role="status">{error || message}</p>
  {/if}
</main>
