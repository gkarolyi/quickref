import { invoke } from '@tauri-apps/api/core';

type Symbol = { id: string; source: string; version: string; kind: string; name: string };
export type SampleEntry = Symbol & { imported?: false; summary: string; signature: string; example: string };
export type InstalledEntry = Symbol & { imported: true };
export type Entry = SampleEntry | InstalledEntry;
export type Source = { id: string; name: string; version: string; attribution: string };
export type ImportedDocument = { url: string; attribution: string; outline: InstalledEntry[] };
export type BrowsePage = { entries: InstalledEntry[]; has_more: boolean };

const browserTest = import.meta.env.DEV && import.meta.env.MODE === 'browser-test';

export async function search(query: string, selected = ''): Promise<Entry[]> {
  if (browserTest) {
    const { default: entries } = await import('../fixtures/library.json');
    const normalized = query.trim().toLowerCase();
    const separator = normalized.indexOf(':');
    const prefix = normalized.slice(0, separator);
    const explicit = separator > 0 && normalized[separator + 1] !== ':' && entries.some((entry) => entry.source.toLowerCase() === prefix);
    const scope = explicit ? prefix : selected;
    const term = explicit ? normalized.slice(separator + 1).trim() : normalized;
    return entries.filter((entry) =>
      (!scope || entry.source.toLowerCase() === scope) && entry.name.toLowerCase().includes(term),
    );
  }
  return invoke('search', { query, scope: selected || null });
}

export const sources = (): Promise<Source[]> => browserTest ? Promise.resolve([]) : invoke('sources');
export const browseSource = (source: Source, page: number): Promise<BrowsePage> =>
  invoke('browse_source', { source: source.id, version: source.version, page });
export const importSource = (path: string): Promise<Source> => invoke('import_source', { path });
export const readDocument = (id: string): Promise<ImportedDocument> => invoke('document', { id });
