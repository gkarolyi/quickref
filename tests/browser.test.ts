import { expect, test } from 'bun:test';
import { createServer } from 'vite';
import { join } from 'node:path';
import { eventually } from './support';

test('keyboard access to Settings, search, outline, and history', async () => {
  const server = await createServer({
    mode: 'browser-test',
    server: { port: 0, ws: false },
  });
  try {
    await server.listen();
    const url = server.resolvedUrls?.local[0];
    if (!url) throw new Error('Vite did not report a local URL');
    await using view = new Bun.WebView({ width: 1120, height: 720 });
    await view.navigate(url);

    const current = `.doc-section[data-current="true"]`;
    const waitForSymbol = (id: string) => eventually(
      () => view.evaluate<string | null>(`document.querySelector('${current}')?.id ?? null`),
      (value) => value === `doc-${id}`, `${id} in the reader`,
    );
    await waitForSymbol('python-enumerate');

    const mac = process.platform === 'darwin';
    expect(await view.evaluate<string>(`document.querySelector('.search-field kbd').textContent`)).toBe(mac ? '⌘L' : 'Ctrl L');
    await view.press('l', { modifiers: [mac ? 'Meta' : 'Control'] });
    await eventually(
      () => view.evaluate<boolean>(`document.activeElement === document.querySelector('input')`),
      Boolean, 'the search field to receive keyboard focus',
    );
    if (mac) {
      // macOS can skip buttons in the Tab order depending on keyboard settings.
      // Start from a focused button so Enter and Escape are tested either way.
      await view.evaluate(`document.querySelector('.settings-button').focus()`);
    } else {
      await view.press('Tab');
    }
    expect(await view.evaluate<boolean>(`document.activeElement.matches('.settings-button')`)).toBe(true);
    await view.press('Enter');
    await eventually(
      () => view.evaluate<boolean>(`document.querySelector('#settings[open] #installed-sources')?.textContent.includes('No sources installed') ?? false`),
      Boolean, 'the empty Installed view in Settings',
    );
    await view.press('Escape');
    await eventually(
      () => view.evaluate<boolean>(`!document.querySelector('#settings[open]') && document.activeElement.matches('.settings-button')`),
      Boolean, 'Escape to close Settings and restore focus to its button',
    );
    await view.press(',', { modifiers: [mac ? 'Meta' : 'Control'] });
    await eventually(() => view.evaluate<boolean>(`!!document.querySelector('#settings[open]')`), Boolean, 'comma shortcut opens Settings');
    await view.press(',', { modifiers: [mac ? 'Meta' : 'Control'] });
    expect(await view.evaluate(`document.querySelectorAll('#settings[open]').length`)).toBe(1);
    await view.press('Escape');
    await view.press('l', { modifiers: [mac ? 'Meta' : 'Control'] });
    await view.type('enumerate');
    await eventually(
      () => view.evaluate<number>(`document.querySelectorAll('[role="option"]').length`),
      (count) => count === 2, 'two matching entries',
    );
    await view.press('ArrowDown');
    await view.press('Enter');
    await waitForSymbol('rust-enumerate');
    expect(await view.evaluate<string>(`document.activeElement.id`)).toBe('reader');
    expect(await view.evaluate<boolean>(`document.querySelector('#results') === null`)).toBe(true);

    await view.click('#outline button:nth-of-type(2)');
    await waitForSymbol('rust-map');
    expect(await view.evaluate<string>(`document.querySelector('#outline [aria-current]').textContent.trim()`)).toContain('Iterator::map');
    await view.press('ArrowLeft', { modifiers: ['Alt'] });
    await waitForSymbol('rust-enumerate');
    await view.click('button[aria-label="Forward"]');
    await waitForSymbol('rust-map');

    await view.press('l', { modifiers: [mac ? 'Meta' : 'Control'] });
    await view.press('Escape');
    expect(await view.evaluate<string>(`document.activeElement.id`)).toBe('reader');
    await waitForSymbol('rust-map');
    await view.click('button[aria-label="Toggle symbol outline"]');
    expect(await view.evaluate<boolean>(`document.querySelector('#outline') === null`)).toBe(true);

    expect(await view.evaluate(`document.querySelector('.search-field select') === null`)).toBe(true);
    await view.press('l', { modifiers: [mac ? 'Meta' : 'Control'] });
    await view.type('py');
    await view.click('#scope-python');
    await eventually(() => view.evaluate<boolean>(`document.activeElement.getAttribute('aria-label') === 'Search symbols in Python'`), Boolean, 'clicking a source suggestion scopes and focuses search');
    await view.press('Backspace');
    expect(await view.evaluate(`!document.querySelector('.scope-chip') && document.activeElement.matches('input[role=combobox]')`)).toBe(true);
  } finally {
    await server.close();
  }
}, 20_000);

test('discovery distinguishes byte progress, extraction, indexing, and a failed install', async () => {
  const server = await createServer({ mode: 'browser-test', server: { port: 0, ws: false } });
  try {
    await server.listen();
    const url = server.resolvedUrls?.local[0];
    if (!url) throw new Error('Vite did not report a local URL');
    await using view = new Bun.WebView({ width: 1120, height: 720 });
    await view.navigate(url);
    const screenshotDir = process.env.QUICKREF_SCREENSHOT_DIR;
    const capture = async (name: string) => {
      if (screenshotDir) await Bun.write(join(screenshotDir, `${name}.png`), await view.screenshot());
    };
    // Control the install stages without a network download or timing assumptions.
    await view.evaluate(`(() => {
      window.__TAURI_INTERNALS__ = {
        transformCallback: () => 1,
        invoke: async (command, args) => {
          if (command === 'docset_catalog') {
            if (args.refresh) return new Promise((_, reject) => { window.failCatalog = reject; });
            return args.provider === 'dash'
              ? [{ id: 'Survey', name: 'Survey Field Guide', provider: 'dash', version: '2.4', size: 0 }] : [];
          }
          if (command === 'docset_versions') return [{ id: '2.4', label: '2.4' }];
          if (command === 'download_docset') {
            window.installStep = (event) => args.progress.onmessage(event);
            return new Promise((resolve, reject) => { window.finishInstall = resolve; window.failInstall = reject; });
          }
          if (command === 'browse_source') return { entries: [], has_more: false };
          throw new Error(command);
        },
      };
    })()`);
    await view.click('.settings-button');
    await view.click('#settings-discover');
    await view.evaluate(`(() => {
      const provider = document.getElementById('docset-provider');
      provider.value = 'dash';
      provider.dispatchEvent(new Event('change', { bubbles: true }));
    })()`);
    const waitFor = (script: string, label: string) => eventually(() => view.evaluate<boolean>(script), Boolean, label);
    await waitFor(`document.querySelector('.catalog-list button')?.textContent.includes('Survey')`, 'fixture in the Dash catalog');
    await view.click('.catalog-list button');
    await waitFor(`!!document.querySelector('#discover-docsets .primary:enabled')`, 'install button enabled');
    await view.click('#discover-docsets .primary');
    const assertStage = (stage: string, label: string) => waitFor(
      `document.querySelector('.install-progress[data-stage="${stage}"] [role=status]')?.textContent === ${JSON.stringify(label)}`,
      label,
    );
    await assertStage('preparing', 'Preparing download…');
    await capture('settings-install-preparing');
    await view.press('Escape');
    expect(await view.evaluate(`!!document.querySelector('#settings[open] #settings-installed:disabled') && !!document.querySelector('#settings .dialog-actions button:last-child:disabled')`)).toBe(true);
    await view.evaluate(`installStep({ stage: 'downloading', part: 'archive', received: 1024, total: null })`);
    await assertStage('downloading', 'Downloading archive…');
    expect(await view.evaluate(`document.querySelector('.install-progress progress').hasAttribute('value')`)).toBe(false);
    expect(await view.evaluate(`document.getElementById('install-bytes').textContent`)).toBe('1.0 KiB received');
    await capture('settings-install-download-indeterminate');
    await view.evaluate(`installStep({ stage: 'downloading', part: 'archive', received: 1024, total: 4096 })`);
    await waitFor(`document.querySelector('.install-progress progress')?.position === 0.25`, '25 percent downloaded');
    expect(await view.evaluate(`document.getElementById('install-bytes').textContent`)).toBe('1.0 KiB / 4.0 KiB');
    await capture('settings-install-download-progress');
    await view.evaluate(`installStep({ stage: 'extracting' })`);
    await assertStage('extracting', 'Extracting archive…');
    expect(await view.evaluate(`!document.getElementById('install-bytes')`)).toBe(true);
    await capture('settings-install-extracting');
    await view.evaluate(`installStep({ stage: 'installing' })`);
    await assertStage('installing', 'Installing documentation files…');
    await capture('settings-install-copying-files');
    await view.evaluate(`installStep({ stage: 'indexing' })`);
    await assertStage('indexing', 'Indexing symbols…');
    await capture('settings-install-indexing');
    await view.evaluate(`failInstall('Indexing symbols failed: fixture error')`);
    await waitFor(`document.querySelector('#discover-docsets [role=alert]')?.textContent === 'Indexing symbols failed: fixture error'`, 'stage-specific failure');
    expect(await view.evaluate(`!document.querySelector('.install-progress') && !!document.querySelector('#discover-docsets .primary:enabled')`)).toBe(true);
    await capture('settings-install-error');
    await view.click('#discover-docsets .primary');
    await assertStage('preparing', 'Preparing download…');
    await view.evaluate(`finishInstall({id: 'survey', name: 'Survey Field Guide', version: '2.4', attribution: ''})`);
    await waitFor(`!!document.querySelector('#discover-docsets .success')`, 'successful retry');
    await capture('settings-install-success');
    await view.click('#discover-docsets .primary');
    await waitFor(`document.activeElement.matches('table[aria-label="Installed docsets"] button[aria-pressed=true]') && document.activeElement.getAttribute('aria-label') === 'Browse Survey Field Guide 2.4 (survey)'`, 'browse the exact installed version in Settings');
    expect(await view.evaluate(`document.querySelectorAll('dialog[open]').length`)).toBe(1);
    if (screenshotDir) {
      await view.click('#settings-discover');
      await view.type('no_such_docset');
      await waitFor(`document.querySelector('#catalog-heading + [role=status]')?.textContent === 'No matching docsets.'`, 'empty catalog filter');
      await capture('settings-discover-no-results');
      await view.click('#discover-docsets .refresh');
      await waitFor(`document.querySelector('#catalog-heading + [role=status]')?.textContent === 'Loading catalog…'`, 'catalog loading');
      await capture('settings-discover-loading');
      await view.evaluate(`failCatalog('Catalog is unavailable in this fixture')`);
      await waitFor(`document.querySelector('#catalog-heading + [role=alert]')?.textContent.includes('Could not load the catalog')`, 'catalog fetch error');
      await capture('settings-discover-error');
    }
  } finally {
    await server.close();
  }
}, 20_000);
