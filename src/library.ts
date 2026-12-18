import { invoke } from '@tauri-apps/api/core';

export type Entry = {
  id: string;
  source: string;
  version: string;
  kind: string;
  name: string;
  summary: string;
  signature: string;
  example: string;
};

export type Search = (query: string) => Promise<Entry[]>;

export const search: Search = async (query) => {
  if (import.meta.env.DEV && import.meta.env.MODE === 'browser-test') {
    const { default: entries } = await import('../fixtures/library.json');
    const [scope, term] = query.toLowerCase().split(':', 2);
    return entries.filter((entry) =>
      (term === undefined || entry.source.toLowerCase() === scope) &&
      entry.name.toLowerCase().includes(term ?? scope),
    );
  }
  return invoke('search', { query });
};
