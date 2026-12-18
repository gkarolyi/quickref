<script lang="ts">
  let { name }: { name: 'back' | 'forward' | 'home' | 'search' | 'clear' | 'outline' } = $props();
</script>

<svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
  {#if name === 'back'}<path d="m15 5-7 7 7 7" />
  {:else if name === 'forward'}<path d="m9 5 7 7-7 7" />
  {:else if name === 'home'}<path d="m3 11 9-8 9 8M6 9v12h12V9m-8 12v-7h4v7" />
  {:else if name === 'search'}<circle cx="10.5" cy="10.5" r="5.5" /><path d="m15 15 4 4" />
  {:else if name === 'clear'}<path d="m6 6 12 12M18 6 6 18" />
  {:else}<rect x="3" y="4" width="18" height="16" rx="2" /><path d="M9 4v16" />
  {/if}
</svg>
