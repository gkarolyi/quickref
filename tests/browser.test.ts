import { expect, test } from 'bun:test';
import { createServer } from 'vite';
import { eventually } from './support';

test('keyboard access to Sources, search, outline, and history', async () => {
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
      await view.evaluate(`document.querySelector('.sources-button').focus()`);
    } else {
      await view.press('Tab');
    }
    expect(await view.evaluate<boolean>(`document.activeElement.matches('.sources-button')`)).toBe(true);
    await view.press('Enter');
    await eventually(
      () => view.evaluate<boolean>(`document.querySelector('#installed-sources[open]')?.textContent.includes('No sources installed') ?? false`),
      Boolean, 'the empty Installed Sources dialog',
    );
    await view.press('Escape');
    await eventually(
      () => view.evaluate<boolean>(`!document.querySelector('#installed-sources[open]') && document.activeElement.matches('.sources-button')`),
      Boolean, 'Escape to close Sources and restore focus to its button',
    );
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
  } finally {
    await server.close();
  }
}, 20_000);
