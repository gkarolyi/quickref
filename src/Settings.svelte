<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import DiscoverDocsets from './DiscoverDocsets.svelte';
  import InstalledSources from './InstalledSources.svelte';
  import { sourceKey, type InstalledEntry, type Source } from './library';

  let { dialog = $bindable(), downloading = $bindable(false), importing, importForm, sources, onopen, oninstalled }: {
    dialog?: HTMLDialogElement;
    downloading?: boolean;
    sources: Source[] | null | undefined;
    onopen: (entry: InstalledEntry) => void;
    importing: boolean;
    importForm: Snippet<[close: () => void]>;
    oninstalled: (source: Source) => void;
  } = $props();

  let view = $state<'installed' | 'discover' | 'import'>('installed');
  const busy = $derived(downloading || importing);
  let loaded = $state(false);
  let selectedKey = $state('');

  function close() {
    if (!busy) dialog?.close();
  }

  async function show(next: typeof view, source?: Source) {
    if (source) selectedKey = sourceKey(source);
    if (next === 'discover') loaded = true;
    view = next;
    await tick();
    if (dialog?.open && view === next) {
      const target = next === 'discover' ? '#docset-filter' : next === 'import' ? '#import-path'
        : source ? '.installed-table button[aria-pressed=true]' : '#settings-installed';
      dialog.querySelector<HTMLElement>(target)?.focus();
    }
  }
</script>

<dialog id="settings" bind:this={dialog} aria-labelledby="settings-title"
  onclose={() => { if (!dialog?.open) { view = 'installed'; loaded = false; } }}
  oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <h2 id="settings-title">Settings</h2>
  <p>Browse installed documentation or add more to your offline library.</p>
  <div class="views" role="group" aria-label="Settings views">
    <button id="settings-installed" type="button" aria-pressed={view === 'installed'}
      disabled={busy} onclick={() => void show('installed')}>Installed</button>
    <button id="settings-discover" type="button" aria-pressed={view === 'discover'}
      disabled={busy} onclick={() => void show('discover')}>Discover</button>
    <button id="settings-import" type="button" aria-pressed={view === 'import'}
      disabled={busy} onclick={() => void show('import')}>Import</button>
  </div>

  <div hidden={view !== 'installed'}>
    <InstalledSources bind:selectedKey {sources} onopen={(entry) => { close(); onopen(entry); }} />
  </div>
  {#if loaded}
    <div hidden={view !== 'discover'}>
      <DiscoverDocsets bind:downloading onclose={close} {oninstalled} onbrowse={(source) => void show('installed', source)} />
    </div>
  {/if}
  {#if view === 'import'}
    {@render importForm(close)}
  {:else}
    <div class="dialog-actions">
      <button type="button" disabled={busy} onclick={close}>Close</button>
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(700px, 94vw); max-height: 90vh; overflow: auto; }
  h2 { font-size: 23px; margin-bottom: 5px; }
  p { margin: 5px 0; }
  .views { display: flex; gap: 6px; border-bottom: 1px solid var(--line); margin: 15px 0 13px; padding-bottom: 9px; }
  .views button { padding: 6px 13px; border: 1px solid var(--line); border-radius: 5px; background: var(--surface); }
  .views button[aria-pressed='true'] { border-color: var(--accent); background: var(--selection); }
  .views button:not(:disabled):hover { background: var(--selection); }
  .dialog-actions { margin-top: 15px; }
</style>
