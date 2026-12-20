import { Action, ActionPanel, getPreferenceValues, Icon, List, openExtensionPreferences } from '@raycast/api';
import { useEffect, useState } from 'react';
import { findSymbols, loadSources, locateQuickRef, symbolLink, type Hit, type Source } from './quickref';

const all = ':all';
const errorMessage = (error: unknown) => error instanceof Error ? error.message : String(error);

export default function Command() {
  const { appPath } = getPreferenceValues<{ appPath?: string }>();
  const [index, setIndex] = useState<{ executable: string; sources: Source[] }>();
  const [setupError, setSetupError] = useState('');
  const [text, setText] = useState('');
  const [scope, setScope] = useState(all);
  const [search, setSearch] = useState<{ key: string; hits: Hit[]; error?: string }>();
  const term = text.trim();
  const key = JSON.stringify([term, scope]);
  const result = search?.key === key ? search : undefined;

  useEffect(() => {
    const controller = new AbortController();
    void locateQuickRef(appPath).then(async (executable) => {
      const sources = await loadSources(executable, controller.signal);
      if (!controller.signal.aborted) setIndex({ executable, sources });
    }).catch((error: unknown) => {
      if (!controller.signal.aborted) setSetupError(errorMessage(error));
    });
    return () => controller.abort();
  }, [appPath]);

  useEffect(() => {
    if (!index || !term || !index.sources.length) return;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      void findSymbols(index.executable, term, scope === all ? '' : scope, controller.signal).then((hits) => {
        if (!controller.signal.aborted) setSearch({ key, hits });
      }).catch(() => {
        if (!controller.signal.aborted) setSearch({ key, hits: [], error: 'Could not search the local QuickRef library.' });
      });
    }, 120);
    return () => { clearTimeout(timer); controller.abort(); };
  }, [index, key, scope, term]);

  const emptyTitle = setupError ? 'QuickRef is unavailable' : result?.error ? 'Search failed' : index && !index.sources.length
    ? 'No installed docsets' : term ? 'No matching symbols' : 'Type a symbol to search';
  return (
    <List isLoading={!setupError && (!index || Boolean(term && index.sources.length && !result))} filtering={false}
      searchBarPlaceholder="Search QuickRef symbols…" onSearchTextChange={setText}
      searchBarAccessory={
        <List.Dropdown tooltip="Filter by docset" value={scope} onChange={setScope}>
          <List.Dropdown.Item title="All Docsets" value={all} />
          {index?.sources.map((source) => <List.Dropdown.Item key={source.id} title={source.name} value={source.id} />)}
        </List.Dropdown>
      }>
      <List.EmptyView title={emptyTitle} icon={Icon.Book}
        description={setupError || result?.error || (index && !index.sources.length ? 'Add one in QuickRef → Settings.' : undefined)}
        actions={<ActionPanel>
          {setupError && <Action title="Open Extension Preferences" onAction={openExtensionPreferences} />}
          <Action.Open title="Open QuickRef" target="quickref://search" />
        </ActionPanel>} />
      {Boolean(term) && result?.hits.map((hit) => (
        <List.Item key={hit.id} title={hit.name} subtitle={`${hit.source} ${hit.version}`} accessories={[{ text: hit.kind }]}
          actions={<ActionPanel><Action.Open title="Open Symbol in QuickRef" target={symbolLink(hit.id)} /></ActionPanel>} />
      ))}
    </List>
  );
}
