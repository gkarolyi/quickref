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
    const normalized = query.trim().toLowerCase();
    const separator = normalized.indexOf(':');
    const prefix = normalized.slice(0, separator);
    const scope = separator > 0 && entries.some((entry) => entry.source.toLowerCase() === prefix) ? prefix : '';
    const term = scope ? normalized.slice(separator + 1).trim() : normalized;
    return entries.filter((entry) =>
      (!scope || entry.source.toLowerCase() === scope) && entry.name.toLowerCase().includes(term),
    );
  }
  return invoke('search', { query });
};
