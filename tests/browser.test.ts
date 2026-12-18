import { expect, test } from 'bun:test';
import { createServer } from 'vite';
import { eventually } from './support';

test('keyboard search opens the selected result', async () => {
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
    await eventually(
      () => view.evaluate<number>(`document.querySelectorAll('[role="option"]').length`),
      (count) => count === 4, 'the sample library',
    );
    const mac = process.platform === 'darwin';
    expect(await view.evaluate<string>(`document.querySelector('.search-shortcut').textContent`)).toBe(mac ? '⌘ K' : 'Ctrl K');
    await view.press('k', { modifiers: [mac ? 'Meta' : 'Control'] });
    await eventually(
      () => view.evaluate<boolean>(`document.activeElement === document.querySelector('input')`),
      Boolean, 'the search field to receive keyboard focus',
    );
    await view.type('enumerate');
    await eventually(
      () => view.evaluate<number>(`document.querySelectorAll('[role="option"]').length`),
      (count) => count === 2, 'two matching entries',
    );
    await view.press('ArrowDown');
    await view.press('Enter');
    expect(await eventually(
      () => view.evaluate<string | null>(`document.querySelector('h1')?.textContent ?? null`),
      (heading) => heading === 'Iterator::enumerate', 'the Rust reference page',
    )).toBe('Iterator::enumerate');
  } finally {
    await server.close();
  }
}, 20_000);
