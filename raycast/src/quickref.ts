import { execFile } from 'node:child_process';
import { access, constants } from 'node:fs/promises';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { promisify } from 'node:util';

const exec = promisify(execFile);
export type Source = { id: string; name: string; version: string };
export type Hit = { id: string; name: string; source: string; version: string; kind: string };

export async function locateQuickRef(appPath?: string) {
  const configured = appPath?.trim();
  if (configured && !isAbsolute(configured)) throw new Error('Set an absolute QuickRef.app path in extension preferences.');
  for (const bundle of configured ? [configured] : [join(homedir(), 'Applications/QuickRef.app'), '/Applications/QuickRef.app']) {
    const executable = join(bundle, 'Contents/MacOS/quickref');
    try {
      await access(executable, constants.X_OK);
      return executable;
    } catch { /* Try the other installation location. */ }
  }
  throw new Error('Install QuickRef.app or set its path in extension preferences.');
}

async function queryIndex<T>(executable: string, args: string[], signal?: AbortSignal): Promise<T> {
  const { stdout } = await exec(executable, ['--raycast', ...args], { signal, timeout: 6500 });
  return JSON.parse(stdout) as T;
}

export async function loadSources(executable: string, signal?: AbortSignal) {
  const versions = await queryIndex<Source[]>(executable, ['sources'], signal);
  return [...new Map(versions.map((source) => [source.id, source])).values()];
}

export const findSymbols = (executable: string, query: string, scope: string, signal?: AbortSignal) =>
  queryIndex<Hit[]>(executable, ['search', query, scope], signal);

export const symbolLink = (id: string) => `quickref://open?id=${encodeURIComponent(id)}`;
