import { Channel, invoke } from '@tauri-apps/api/core';

type Symbol = { id: string; source: string; version: string; kind: string; name: string };
export type SampleEntry = Symbol & { imported?: false; summary: string; signature: string; example: string };
export type InstalledEntry = Symbol & { imported: true };
export type Entry = SampleEntry | InstalledEntry;
export type Source = { id: string; name: string; version: string; attribution: string };
export type ImportedDocument = { url: string; attribution: string; outline: InstalledEntry[] };
export type BrowsePage = { entries: InstalledEntry[]; has_more: boolean };
export type Provider = 'devdocs' | 'dash';
export type Docset = { id: string; name: string; provider: Provider; version: string; size: number; attribution: string | null };
export type DocsetVersion = { id: string; label: string };
export type InstallProgress =
  | { stage: 'preparing' | 'extracting' | 'installing' | 'indexing' }
  | { stage: 'downloading'; part: 'archive' | 'pages' | 'symbol_index'; received: number; total: number | null };
export const sourceKey = (source: Source) => JSON.stringify([source.id, source.version]);

const browserTest = import.meta.env.DEV && import.meta.env.MODE === 'browser-test';

export type LaunchRequest = { action: 'search'; query: string; scope: string } | { action: 'open'; id: string };
export const launchSymbol = (id: string): Promise<InstalledEntry | null> => invoke('launch_symbol', { id });
export const watchLaunches = (receive: (request: LaunchRequest) => void): Promise<void> =>
  browserTest ? Promise.resolve() : invoke('watch_launches', { listener: new Channel(receive) });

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
export const docsetCatalog = (provider: Provider, refresh: boolean): Promise<Docset[]> =>
  invoke('docset_catalog', { provider, refresh });
export const docsetVersions = (docset: Docset): Promise<DocsetVersion[]> =>
  invoke('docset_versions', { provider: docset.provider, id: docset.id });
export function downloadDocset(docset: Docset, version: string, onProgress: (event: InstallProgress) => void): Promise<Source> {
  const progress = new Channel<InstallProgress>(onProgress);
  return invoke('download_docset', docset.provider === 'devdocs'
    ? { provider: docset.provider, id: version, progress }
    : { provider: docset.provider, id: docset.id, version: version || null, progress });
}
