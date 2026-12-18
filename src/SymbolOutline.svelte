<script lang="ts">
  import type { Entry } from './library';

  let { entries, current, onopen }: {
    entries: Entry[];
    current: string;
    onopen: (entry: Entry) => void;
  } = $props();
  const groups = $derived.by(() => {
    const grouped = new Map<string, Entry[]>();
    for (const entry of entries) {
      const group = grouped.get(entry.kind);
      if (group) group.push(entry);
      else grouped.set(entry.kind, [entry]);
    }
    return grouped;
  });
</script>

<aside id="outline" aria-label="Symbol outline" class="outline">
  {#each [...groups] as [kind, symbols] (kind)}
    <section aria-label={`${kind}s`}>
      <h2>{kind}s</h2>
      {#each symbols as entry (entry.id)}
        <button class="symbol-row" aria-current={entry.id === current ? 'location' : undefined} onclick={() => onopen(entry)}>
          <span class="symbol-badge" class:method={kind === 'Method'} aria-hidden="true">{kind === 'Function' ? 'ƒ' : kind[0].toLowerCase()}</span>
          <span class="symbol-name">{entry.name}</span>
        </button>
      {/each}
    </section>
  {/each}
</aside>
