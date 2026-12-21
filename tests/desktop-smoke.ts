import { Database } from 'bun:sqlite';
import { cp, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { eventually } from './support';
import { pressReadingSizeShortcut, pressX11Keys } from './x11-keyboard';
import { findSymbols, loadSources, symbolLink } from '../raycast/src/quickref';

type Session = { sessionId: string };
type Element = { 'element-6066-11e4-a52e-4f735466cecf': string };
const temporary = await mkdtemp(join(tmpdir(), 'quickref-smoke-'));
const app = resolve(process.argv[2] ?? 'target/debug/quickref');
const screenshot = resolve(process.env.QUICKREF_SCREENSHOT ?? 'artifacts/quickref.png');
const gallery = process.env.QUICKREF_SCREENSHOT_DIR;
const captureGallery = (name: string, frame = false) => gallery ? capture(join(gallery, `${name}.png`), frame) : undefined;
const dashScreenshot = join(dirname(screenshot), 'quickref-dash-reader.png');
const symbolSearchScreenshot = join(dirname(screenshot), 'quickref-symbol-search.png');
const fixture = (name: string) => resolve('fixtures', name);
const orbit = join(temporary, 'orbit.quickref');
const expandedOrbit = join(temporary, 'orbit-expanded.quickref');
const survey = join(temporary, 'Survey.docset');
const dataHome = join(temporary, 'data');
const live = process.env.QUICKREF_LIVE_DOCSETS === '1';
const liveDash = process.env.QUICKREF_LIVE_DASH;
let requests = 0;
const trap = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch() { requests++; return new Response('Unexpected documentation request'); } });

const availablePort = () => Bun.listen({ hostname: '127.0.0.1', port: 0, socket: { data() {} } });
const listener = availablePort();
const nativeListener = availablePort();
const port = listener.port;
const nativePort = nativeListener.port;
listener.stop();
nativeListener.stop();
const origin = `http://127.0.0.1:${port}`;
process.env.XDG_DATA_HOME = dataHome;
const desktopEnvironment = { ...process.env, XDG_CACHE_HOME: join(temporary, 'cache') };
const driver = Bun.spawn(['tauri-driver', '--port', String(port), '--native-port', String(nativePort)], {
  stdout: 'inherit', stderr: 'inherit',
  env: {
    ...desktopEnvironment,
    // WebKit's accelerated snapshot can omit tiles from very long documentation pages.
    ...(live ? { WEBKIT_DISABLE_COMPOSITING_MODE: '1' } : {}),
  },
});

async function webdriver<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  const response = await fetch(`${origin}${path}`, {
    method, signal: AbortSignal.timeout(15_000),
    ...(body === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }),
  });
  const { value } = await response.json() as { value: T };
  if (!response.ok) throw new Error(`${method} ${path}: ${JSON.stringify(value)}`);
  return value;
}

let session: string | undefined;
async function start(args: string[] = []) {
  const { sessionId } = await webdriver<Session>('/session', 'POST', {
    capabilities: { alwaysMatch: { 'tauri:options': { application: app, args } } },
  });
  session = `/session/${sessionId}`;
}
async function stop() {
  if (session) await webdriver(session, 'DELETE');
  session = undefined;
}
const readPage = <T>(script: string) => webdriver<T>(`${session}/execute/sync`, 'POST', { script, args: [] });
const element = (value: string) => webdriver<Element>(`${session}/element`, 'POST', { using: 'css selector', value });
const elementPath = (el: Element) => `${session}/element/${el['element-6066-11e4-a52e-4f735466cecf']}`;
const click = async (selector: string) => webdriver(`${elementPath(await element(selector))}/click`, 'POST', {});
const key = async (selector: string, text: string) => webdriver(`${elementPath(await element(selector))}/value`, 'POST', { text });
const chord = (modifier: string, value: string) => webdriver(`${session}/actions`, 'POST', { actions: [{ type: 'key', id: 'keyboard', actions: [
  { type: 'keyDown', value: modifier }, { type: 'keyDown', value },
  { type: 'keyUp', value }, { type: 'keyUp', value: modifier },
] }] });
const check = (condition: unknown, message: string) => { if (!condition) throw new Error(message); };
const searchInput = 'input[role=combobox]';
const visibleHeading = () => readPage<string>(`return document.querySelector('.imported-heading h1')?.textContent`);
const heading = () => readPage<string>(`return !document.querySelector('.imported-content[aria-busy=true]') && document.querySelector('.imported-heading h1')?.textContent`);
const options = () => readPage<string[]>(`return Array.from(document.querySelectorAll('[role=option] .symbol-name'), el => el.textContent)`);
const settingsDialog = '#settings';
const browsedSymbols = () => readPage<string[]>(`return Array.from(document.querySelectorAll('.browse-symbols .symbol-name'), el => el.textContent)`);
const selectVersion = (version: string) => click(`.installed-table button[data-source-key='${JSON.stringify(['orbit', version])}']`);

async function search(term: string, expected: string[]) {
  const focused = () => readPage<string>(`return document.activeElement.tagName + ':' + document.activeElement.id;`);
  const before = await focused();
  await chord('\uE009', 'l');
  await eventually(focused, (el) => el === 'INPUT:', `Ctrl+L to focus search for ${term} (initial focus ${before})`);
  await key(searchInput, term);
  await eventually(options, (names) => JSON.stringify(names) === JSON.stringify(expected), `ranked results for ${term}`);
}

async function importPath(path: string) {
  await click('.settings-button');
  await click('#settings-import');
  await key('#import-path', path);
  await key('#import-path', '\uE007');
}

async function assertFragment(fragment: string, asset = false) {
  // WebDriver may inspect the sandboxed browsing context; the parent cannot.
  await eventually(() => readPage<boolean>(`const frame = document.querySelector('iframe'); return !!frame && frame.getAttribute('sandbox') === '' && frame.contentDocument === null;`), Boolean, 'opaque sandboxed frame');
  await webdriver(`${session}/frame`, 'POST', { id: await element('iframe') });
  try {
    const target = JSON.stringify(fragment);
    await eventually(() => readPage<boolean>(`
      const target = document.getElementById(${target}) || document.getElementsByName(${target})[0];
      return !!target && decodeURIComponent(location.hash.slice(1)) === ${target}
        && target.getBoundingClientRect().top >= 0 && target.getBoundingClientRect().top < 95
        && getComputedStyle(document.body).paddingTop === '24px';
    `), Boolean, `styled reader scrolled to ${fragment}`);
    check(await readPage<boolean>(`return typeof window.__TAURI_INTERNALS__ === 'undefined' && typeof window.__TAURI__ === 'undefined';`), 'Tauri API leaked into the imported frame');
    check(await readPage<boolean>(`return !document.querySelector('script,base,link,iframe,form,svg,[onload],[href],[srcset]');`), 'Active HTML survived sanitization');
    if (asset) await eventually(() => readPage<boolean>(`return document.querySelector('img')?.naturalWidth === 124;`), Boolean, 'the offline local raster asset');
  } finally {
    await webdriver(`${session}/frame`, 'POST', { id: null });
    // WebKit's automation can leave keystrokes targeted at the previously
    // inspected frame even after switching context. Restore the top UI target.
    await click('.imported-heading h1');
  }
}

async function assertPaintedFragment(path?: string) {
  let png = '';
  // Inspect the screenshot before switching into the iframe or interacting with it.
  // Anchor geometry alone still passes when WebKit has not painted the viewport.
  await eventually(async () => {
    png = await webdriver<string>(`${session}/screenshot`);
    return webdriver<boolean>(`${session}/execute/async`, 'POST', {
      args: [png],
      script: `
        const [png, done] = arguments;
        const frame = document.querySelector('#reader iframe');
        if (!frame) return done(false);
        const image = new Image();
        image.onerror = () => done(false);
        image.onload = () => {
          const rect = frame.getBoundingClientRect();
          const sx = image.width / innerWidth, sy = image.height / innerHeight;
          const canvas = document.createElement('canvas');
          canvas.width = Math.floor(rect.width * sx);
          canvas.height = Math.floor(Math.min(rect.height, 160) * sy);
          if (!canvas.width || !canvas.height) return done(false);
          const ctx = canvas.getContext('2d');
          ctx.drawImage(image, -Math.round(rect.left * sx), -Math.round(rect.top * sy));
          const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
          let outline = 0, text = 0;
          for (let i = 0; i < pixels.length; i += 4) {
            const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
            if (r < 75 && g > 100 && g < 165 && b > 165) outline++;
            if (r > 180 && g > 180 && b > 180) text++;
          }
          done(outline > 20 && text > 100);
        };
        image.src = 'data:image/png;base64,' + png;
      `,
    });
  }, Boolean, 'painted Dash fragment highlight and text without scrolling');
  if (path) await Bun.write(path, Buffer.from(png, 'base64'));
}

async function offlineSmoke() {
  const cache = join(dataHome, 'org.quickref.desktop', 'cache');
  await Bun.write(join(cache, 'devdocs-catalog.json'), JSON.stringify([
    { name: 'Orbit Toolkit', slug: 'orbit', release: '1.3.0' },
    { name: 'Orbit Toolkit', slug: 'orbit~1.2', release: '1.2.0' },
    { name: 'Survey Field Guide', slug: 'survey', release: '2.4' },
  ]));
  await Bun.write(join(cache, 'dash-manifest.json'), JSON.stringify({ Orbit_Dash: { title: 'Orbit for Dash' } }));
  await Bun.write(join(cache, 'dash-catalog.json'), JSON.stringify([{ name: 'Orbit_Dash', title: 'Orbit for Dash', versions: [null, '1.3.0'] }]));
  await cp(fixture('orbit.quickref'), orbit, { recursive: true });
  await cp(orbit, expandedOrbit, { recursive: true });
  const manifest = await Bun.file(join(orbit, 'manifest.json')).json();
  await Bun.write(join(expandedOrbit, 'manifest.json'), JSON.stringify({ ...manifest, version: '1.3.0' }));
  const indexed = await Bun.file(join(orbit, 'symbols.json')).json();
  const extraSymbols = Array.from({ length: 51 }, (_, index) => ({
    ...indexed[0], name: `browseSymbol${String(51 - index).padStart(2, '0')}`,
  }));
  await Bun.write(join(expandedOrbit, 'symbols.json'), JSON.stringify(extraSymbols));
  await cp(fixture('Survey.docset'), survey, { recursive: true });
  const page = join(survey, 'Contents/Resources/Documents/bearings.html');
  // Put the legacy named anchor far enough down to exercise WebKit's tiled painting.
  const introduction = '<p>Survey field notes: record each measurement and its reference point before moving to the next station.</p>'.repeat(400);
  await Bun.write(page, (await Bun.file(page).text()).replaceAll('31979', String(trap.port))
    .replace('<h2><a name=', `${introduction}<h2><a name=`));

  await start();
  await eventually(() => readPage<string>(`return document.querySelector('.doc-section[data-current="true"]')?.id`),
    (id) => id === 'doc-python-enumerate', 'empty-profile sample library');
  await eventually(() => readPage<number>(`return document.querySelector('.app-logo')?.naturalWidth ?? 0;`), (width) => width > 0, 'QuickRef SVG logo in the toolbar');
  await capture(join(dirname(screenshot), 'quickref-logo.png'));
  if (gallery) {
    const example = '.doc-section[data-current="true"] details';
    await click(`${example} summary`);
    await eventually(() => readPage<boolean>(`return !!document.querySelector('${example}[open]');`), Boolean, 'expanded sample example');
    await captureGallery('reader-sample-expanded-example');
    await click(`${example} summary`);
    await readPage(`document.getElementById('reader').focus({ preventScroll: true });`);
  }
  const sampleHeadingHeight = () => readPage<number>(`return document.querySelector('.doc-section[data-current="true"] h2').getBoundingClientRect().height;`);
  check(await readPage<boolean>(`return document.activeElement.id === 'reader';`), 'Sample reader was not focused');
  const sampleSize = await sampleHeadingHeight();
  pressReadingSizeShortcut('+');
  await eventually(sampleHeadingHeight, (height) => height > sampleSize, 'Ctrl+plus enlarged the sample reader');
  pressReadingSizeShortcut('-');
  await eventually(sampleHeadingHeight, (height) => height === sampleSize, 'Ctrl+minus restored the sample reader');
  await click('.settings-button');
  check(await readPage<boolean>(`return document.querySelector('${settingsDialog}[open]')?.textContent.includes('No sources installed')`), 'The sample was not distinguished from installed sources');
  await captureGallery('settings-installed-empty');
  await key(`${settingsDialog} button`, '\uE00C');
  await eventually(() => readPage<boolean>(`return !document.querySelector('${settingsDialog}[open]') && document.activeElement.matches('.settings-button')`), Boolean, 'Escape returned focus to Settings');
  await openDiscovery();
  await eventually(catalogNames, (names) => names.length === 2, 'unfiltered offline catalog');
  await captureGallery('settings-discover-catalog');
  await key('#docset-filter', 'orbit');
  await eventually(catalogNames, (names) => JSON.stringify(names) === '["Orbit Toolkit"]', 'a filtered, grouped offline catalog');
  await click('.catalog-list button');
  await eventually(() => readPage<string[]>(`return Array.from(document.querySelectorAll('#docset-version option'), option => option.textContent);`),
    (versions) => JSON.stringify(versions) === '["1.3.0","1.2.0"]', 'offline version selection');
  await click('#docset-provider option[value=dash]');
  await eventually(catalogNames, (names) => JSON.stringify(names) === '["Orbit for Dash"]', 'switching to the cached Dash / Zeal catalog');
  await captureGallery('settings-discover-dash-catalog');
  await click('#docset-provider option[value=devdocs]');
  await eventually(catalogNames, (names) => JSON.stringify(names) === '["Orbit Toolkit"]', 'switching back to the cached DevDocs catalog');
  await click('.catalog-list button');
  await eventually(() => readPage<string>(`return document.querySelector('#docset-version').value;`), (version) => version === 'orbit', 'DevDocs version details');
  await click('#settings-installed');
  check(await readPage<boolean>(`return document.querySelector('#settings-installed').getAttribute('aria-pressed') === 'true' && document.querySelector('#discover-docsets').parentElement.hidden;`), 'Installed did not replace Discover in Settings');
  await click('#settings-discover');
  check(await readPage<boolean>(`return document.querySelectorAll('dialog[open]').length === 1 && document.querySelector('#docset-filter').value === 'orbit';`), 'Switching views reopened a dialog or lost the catalog filter');
  await capture(join(dirname(screenshot), 'quickref-settings-discover.png'));
  await key('#docset-filter', '\uE00C');
  await eventually(() => readPage<boolean>(`return !document.querySelector('${settingsDialog}[open]') && document.activeElement.matches('.settings-button');`), Boolean, 'Escape closed Settings from discovery');
  await click('.settings-button');
  await click('#settings-import');
  await eventually(() => readPage<boolean>(`return document.activeElement.id === 'import-path' && document.querySelectorAll('dialog[open]').length === 1 && !document.querySelector('.toolbar .import-button');`), Boolean, 'Import focused inside Settings only');
  await capture(join(dirname(screenshot), 'quickref-settings-import.png'));
  await key('#import-path', join(temporary, 'missing.quickref'));
  await key('#import-path', '\uE007');
  await eventually(() => readPage<string>(`return document.querySelector('dialog [role=alert]')?.textContent`),
    (message) => message?.includes('missing.quickref'), 'readable import error');
  await captureGallery('settings-import-error');
  await click('#settings-installed');
  await click(`${settingsDialog} .dialog-actions button:last-child`);
  // The failed path remains editable when reopening Settings → Import.
  await click('.settings-button');
  await click('#settings-import');
  await webdriver(`${elementPath(await element('#import-path'))}/clear`, 'POST', {});
  await key('#import-path', orbit);
  await key('#import-path', '\uE007');
  await eventually(heading, (name) => name === 'rotate', 'QuickRef pack import');
  await importPath(survey);
  await eventually(heading, (name) => name === 'rotate' || name === 'bearing', 'Dash docset import');
  await importPath(expandedOrbit);
  await eventually(() => readPage<boolean>(`return !document.querySelector('dialog[open]')`), Boolean, 'second version installed');
  await click('.settings-button');
  const installedLabels = () => readPage<string[]>(`return Array.from(document.querySelectorAll('.installed-table tbody tr'), row => Array.from(row.cells).slice(0, 3).map(cell => cell.textContent).join(' | '))`);
  const expectedLabels = ['Orbit Toolkit | 1.2.0 | orbit', 'Orbit Toolkit | 1.3.0 | orbit', 'Survey Field Guide | 2.4 | survey'];
  const hasAllVersions = (labels: string[]) => JSON.stringify(labels) === JSON.stringify(expectedLabels);
  await eventually(installedLabels, hasAllVersions, 'separate versions immediately after import');
  await stop();
  await Promise.all([orbit, expandedOrbit, survey].map((path) => rm(path, { recursive: true })));

  await start();
  await eventually(heading, Boolean, 'automatically opened installed content after restarting');
  check(await readPage<boolean>(`
    const input = document.querySelector('${searchInput}');
    return input.spellcheck === false && input.getAttribute('autocorrect') === 'off'
      && input.getAttribute('autocapitalize') === 'off';
  `), 'Symbol search must opt out of spelling corrections and automatic capitalization');
  const literalQuery = 'Orbit::Frame '; // A word boundary where a text service may commit a correction.
  await search(literalQuery, ['Orbit::Frame']);
  const searchValue = () => readPage<string>(`return document.querySelector('${searchInput}').value;`);
  check(await searchValue() === literalQuery, 'Typing changed the literal symbol query');
  await capture(symbolSearchScreenshot);
  await key(searchInput, '\uE007');
  await eventually(heading, (name) => name === 'Orbit::Frame', 'opening the literal symbol result');
  check(await searchValue() === literalQuery, 'Leaving search changed the literal symbol query');

  await search('rotate', ['rotate', 'rotate', 'rotateAxis', 'reorganizeTiltAngleToEast']);
  await key(searchInput, '\uE00C');
  check(await readPage<boolean>(`return document.activeElement.id === 'reader' && !document.querySelector('#results');`), 'Esc did not return focus to the reader');
  if (gallery) {
    await search('no_such_symbol', []);
    await eventually(() => readPage<boolean>(`return document.querySelector('.search-popover [role=status]')?.textContent === 'No matching symbols.'`), Boolean, 'empty symbol search');
    await captureGallery('search-no-results');
    await key(searchInput, '\uE00C');
  }

  await search('survey:rotate', ['rotate']);
  await key(searchInput, '\uE007');
  await eventually(() => readPage<string>(`return document.querySelector('.imported-heading .doc-source')?.textContent`),
    (source) => source === 'Survey Field Guide 2.4', 'the Dash result in the reader');
  await assertPaintedFragment(dashScreenshot);
  await assertFragment('//apple_ref/func/rotate');
  await readPage(`
    const schedule = window.requestAnimationFrame;
    window.requestAnimationFrame = function(callback) {
      if (!document.querySelector('iframe.staging')) return schedule.call(window, callback);
      window.requestAnimationFrame = schedule;
      window.finishNavigation = () => schedule.call(window, callback);
      return 0;
    };
  `);
  await click('#outline section[aria-label=Guides] .symbol-row');
  await eventually(() => readPage<boolean>(`return typeof window.finishNavigation === 'function';`), Boolean, 'staged reader frame');
  check(await visibleHeading() === 'rotate', 'Previous document header disappeared during navigation');
  check(await readPage<boolean>(`return Boolean(document.querySelector('iframe.staging[inert]') && document.querySelector('iframe:not(.staging)'));`), 'The replacement displaced the visible frame before paint');
  await capture(join(dirname(screenshot), 'quickref-reader-transition.png'), true);
  await readPage(`window.finishNavigation();`);
  await eventually(heading, (name) => name === 'bearing', 'the Dash ID anchor on the same page');
  await assertPaintedFragment();
  await assertFragment('bearing');
  await click('button[aria-label=Back]');
  await eventually(heading, (name) => name === 'rotate', 'back to the deep Dash anchor');
  await assertPaintedFragment();
  await assertFragment('//apple_ref/func/rotate');

  await search('orbit:rotate', ['rotate', 'rotateAxis', 'reorganizeTiltAngleToEast']);
  await key(searchInput, '\uE007');
  await eventually(heading, (name) => name === 'rotate', 'the exact QuickRef result');
  await assertFragment('rotate(angle)', true);
  await search('orbit', ['Orbit::Frame']);
  await captureGallery('search-source-suggestion');
  await key(searchInput, '\uE004');
  check(await readPage<boolean>(`const input = document.activeElement; return input.matches('${searchInput}') && input.value === '' && document.querySelector('.scope-chip').textContent.includes('Orbit Toolkit');`), 'Tab did not scope search and keep focus in the textbox');
  await key(searchInput, 'rotate');
  await eventually(options, (names) => JSON.stringify(names) === '["rotate","rotateAxis","reorganizeTiltAngleToEast"]', 'only Orbit symbols with a source scope');
  await capture(join(dirname(screenshot), 'quickref-scoped-search.png'));
  await key(searchInput, '\uE015');
  await key(searchInput, '\uE007');
  await eventually(heading, (name) => name === 'rotateAxis', 'arrow-key selection and Enter');
  await assertFragment('rotate-axis', true);
  check(await readPage<boolean>(`return document.activeElement.id === 'reader' && document.querySelector('#outline [aria-current]').textContent.includes('rotateAxis');`), 'Reader focus or outline selection was lost');
  await click('.scope-chip');
  await eventually(options, (names) => names.filter((name) => name === 'rotate').length === 2, 'clearing the scope restores global search');
  await key(searchInput, '\uE00C');

  await chord('\uE00A', '\uE012');
  await eventually(heading, (name) => name === 'rotate', 'Back across fragments');
  await assertFragment('rotate(angle)', true);
  await click('button[aria-label=Forward]');
  await eventually(heading, (name) => name === 'rotateAxis', 'Forward across fragments');
  await assertFragment('rotate-axis', true);
  await click('.settings-button');
  await eventually(installedLabels, hasAllVersions, 'separate versions after restart');
  await selectVersion('1.2.0');
  await eventually(browsedSymbols, (names) => JSON.stringify(names) === JSON.stringify(['Orbit::Frame', 'reorganizeTiltAngleToEast', 'rotate', 'rotateAxis']), 'only the original version’s symbols in alphabetical order');
  await selectVersion('1.3.0');
  await eventually(browsedSymbols, (names) => names.length === 50 && names.every((name, i) => name === extraSymbols[50 - i].name), '50 sorted symbols from only the expanded version');
  await click('.browse-pages button:last-child');
  await eventually(browsedSymbols, (names) => names.length === 1 && names[0] === 'browseSymbol51', 'symbol beyond the first 50');
  await captureGallery('settings-installed-symbol-pagination');
  await click('.browse-pages button:first-child');
  await eventually(browsedSymbols, (names) => names.length === 50 && names[0] === 'browseSymbol01', 'Previous page returned to the start');
  await click('.browse-pages button:last-child');
  await eventually(browsedSymbols, (names) => names.length === 1 && names[0] === 'browseSymbol51', 'Next page returned to the same symbol');
  await key('.browse-symbols button', '\uE007');
  await eventually(heading, (name) => name === 'browseSymbol51', 'opening a browsed symbol with Enter');
  check(await readPage<boolean>(`return !document.querySelector('${settingsDialog}[open]') && document.activeElement.id === 'reader' && document.querySelector('.imported-heading .doc-source').textContent === 'Orbit Toolkit 1.3.0'`), 'Opening a symbol did not return focus to the exact version in the reader');
  await assertFragment('rotate(angle)', true);
  await chord('\uE00A', '\uE012');
  await eventually(heading, (name) => name === 'rotateAxis', 'Back from a browsed symbol');
  await assertFragment('rotate-axis', true);
  await click('button[aria-label=Forward]');
  await eventually(heading, (name) => name === 'browseSymbol51', 'Forward to a browsed symbol');
  await assertFragment('rotate(angle)', true);
  check(requests === 0, `Imported HTML reached the network (${requests} requests)`);

  await click('.settings-button');
  await chord('\uE009', 'l');
  await eventually(() => readPage<boolean>(`return !document.querySelector('${settingsDialog}[open]') && document.activeElement.matches('input[role=combobox]')`), Boolean, 'Ctrl+L returned to symbol search from Settings');
  await key(searchInput, '\uE00C');
  await chord('\uE00A', '\uE012');
  await eventually(heading, (name) => name === 'rotateAxis', 'original fixture in reader for screenshot');
  await readPage(`document.querySelector('#reader iframe').focus({ preventScroll: true });`);
  check(await readPage<boolean>(`return document.activeElement === document.querySelector('#reader iframe');`), 'The reader iframe was not focused before Ctrl+,');
  pressX11Keys(['Control_L', 'comma']);
  await eventually(() => readPage<boolean>(`return !!document.querySelector('#settings[open]');`), Boolean, 'Ctrl+, opened Settings from the reader iframe');
  await selectVersion('1.2.0');
  await eventually(browsedSymbols, (names) => names.length === 4, 'visible installed source for screenshot');

  await capture(screenshot, true);
  await click(`${settingsDialog} .dialog-actions button:last-child`);
  await eventually(() => readPage<boolean>(`return !document.querySelector('${settingsDialog}[open]');`), Boolean, 'Settings closed before reader shortcuts');
  await assertReaderShortcuts();

  const legacy = join(temporary, 'Compass.docset');
  await cp(fixture('legacy-dash'), legacy, { recursive: true });
  const resources = join(legacy, 'Contents/Resources');
  const db = new Database(join(resources, 'docSet.dsidx'), { create: true });
  try { db.exec(await Bun.file(join(resources, 'index.sql')).text()); }
  finally { db.close(); }
  await importPath(legacy);
  await eventually(() => readPage<boolean>(`return !document.querySelector('dialog[open]');`), Boolean, 'legacy Dash import');
  await rm(legacy, { recursive: true });
  await search('compass:trueNorth', ['trueNorth']);
  await key(searchInput, '\uE007');
  await eventually(heading, (name) => name === 'trueNorth', 'legacy Dash symbol in the reader');
  await assertFragment('//apple_ref/func/trueNorth');
  await capture(join(dirname(screenshot), 'quickref-legacy-dash.png'), true);
  await assertQuicklinks();
  console.log(`Desktop import/restart/browsing/reader smoke passed. Screenshot: ${screenshot}`);
}

async function assertQuicklinks() {
  const launch = async (url: string) => {
    const child = Bun.spawn([app, url], { env: desktopEnvironment, stderr: 'inherit' });
    try {
      check(await Promise.race([child.exited, Bun.sleep(5000).then(() => 'timeout')]) === 0, 'The warm link did not hand off to the running window');
    } finally {
      if (child.exitCode === null) child.kill();
    }
  };
  const value = () => readPage<string | null>(`return document.activeElement?.matches('${searchInput}') ? document.activeElement.value : null`);
  await click('.settings-button');
  await launch('quickref://search?q=rotate');
  await eventually(value, (text) => text === 'rotate', 'warm Quicklink replacing Settings with a global search');
  await eventually(options, (names) => names.filter((name) => name === 'rotate').length === 2, 'warm Quicklink searches multiple docsets');
  await capture(join(dirname(screenshot), 'quickref-quicklink-all.png'));
  await launch('quickref://import?q=ignored');
  check(await value() === 'rotate', 'An unsupported URL changed the search');
  await stop();
  await start(['quickref://search?scope=orbit&q=Orbit%3A%3AFrame']);
  await eventually(value, (text) => text === 'Orbit::Frame', 'cold Quicklink preserved the decoded query and search focus');
  await eventually(options, (names) => JSON.stringify(names) === '["Orbit::Frame"]', 'cold Quicklink returned the scoped result');
  check(await readPage<string>(`return document.querySelector('.scope-chip span')?.textContent`) === 'Orbit Toolkit', 'The Quicklink did not select Orbit');
  await capture(join(dirname(screenshot), 'quickref-quicklink-scoped.png'));
  await key(searchInput, '\uE007');
  await eventually(heading, (name) => name === 'Orbit::Frame', 'opening the Quicklink search result');

  const scopes = await loadSources(app);
  check(scopes.map((source) => source.id).sort().join(',') === 'compass,orbit,survey', 'The Raycast source selector did not group versions');
  const all = await findSymbols(app, 'rotate', '');
  const scoped = await findSymbols(app, 'rotate', 'survey');
  check(all.filter((hit) => hit.name === 'rotate').length === 2 && scoped.length === 1 && scoped[0].version === '2.4', 'The Raycast CLI did not preserve ranking and scope');
  await launch(symbolLink(scoped[0].id));
  await eventually(heading, (name) => name === 'rotate', 'opening an exact Raycast result on the running desktop');
  await assertFragment('//apple_ref/func/rotate');
  await assertPaintedFragment(join(dirname(screenshot), 'quickref-raycast-handoff.png'));
  await stop();
  await start([symbolLink(scoped[0].id)]);
  await eventually(heading, (name) => name === 'rotate', 'opening an exact Raycast result on cold launch');
  await assertFragment('//apple_ref/func/rotate');
}

async function assertReaderShortcuts() {
  const inFrame = async <T>(action: () => Promise<T>) => {
    await webdriver(`${session}/frame`, 'POST', { id: await element('#reader iframe') });
    try { return await action(); }
    finally { await webdriver(`${session}/frame`, 'POST', { id: null }); }
  };
  await readPage(`document.querySelector('#reader iframe').focus({ preventScroll: true });`);
  const layout = () => readPage<{ focused: boolean; frameWidth: number; toolbarHeight: number }>(`
    const frame = document.querySelector('#reader iframe');
    return { focused: document.activeElement === frame, frameWidth: frame.getBoundingClientRect().width,
      toolbarHeight: document.querySelector('.toolbar').getBoundingClientRect().height };
  `);
  const measureText = async () => {
    const { frameWidth } = await layout();
    return inFrame(() => readPage<number>(`
      const range = document.createRange();
      range.selectNodeContents(document.getElementById('rotate-axis'));
      return range.getBoundingClientRect().width * ${frameWidth} / innerWidth;
    `));
  };
  const initial = await layout();
  check(initial.focused, 'Imported document iframe was not focused');
  const normal = await measureText();
  await capture(join(dirname(screenshot), 'quickref-reader-size-default.png'), true);
  for (let i = 0; i < 3; i++) pressReadingSizeShortcut('+');
  await eventually(measureText, (width) => width > normal * 1.2, 'Ctrl+plus enlarged the focused imported document');
  const enlarged = await layout();
  check(enlarged.focused && Math.abs(enlarged.frameWidth - initial.frameWidth) < 1 && enlarged.toolbarHeight === initial.toolbarHeight,
    'Scaling the document changed focus, reader width, or toolbar size');
  await capture(join(dirname(screenshot), 'quickref-reader-size-larger.png'), true);
  for (let i = 0; i < 3; i++) pressReadingSizeShortcut('-');
  await eventually(measureText, (width) => Math.abs(width - normal) < 1, 'Ctrl+minus restored the focused imported document');
  if (gallery) {
    await click('button[aria-label="Toggle symbol outline"]');
    await eventually(() => readPage<boolean>(`return !document.querySelector('#outline')`), Boolean, 'full-width reader');
    await captureGallery('reader-outline-hidden', true);
    await click('button[aria-label="Toggle symbol outline"]');
  }
}

const catalogNames = () => readPage<string[]>(`return Array.from(document.querySelectorAll('.catalog-list .symbol-name'), el => el.textContent);`);
async function openDiscovery() {
  await click('.settings-button');
  await click('#settings-discover');
  await eventually(() => readPage<boolean>(`return document.activeElement.id === 'docset-filter';`), Boolean, 'focus in the discovery filter');
}

async function capture(path: string, frame = false) {
  // WebKit's screenshot can lag behind DOM updates; wait for painted frames.
  const afterPaint = () => webdriver(`${session}/execute/async`, 'POST', {
    script: 'const done = arguments[arguments.length - 1]; requestAnimationFrame(() => requestAnimationFrame(() => done()));',
    args: [],
  });
  if (frame) {
    await webdriver(`${session}/frame`, 'POST', { id: await element('iframe') });
    try { await afterPaint(); }
    finally { await webdriver(`${session}/frame`, 'POST', { id: null }); }
  }
  await afterPaint();
  const png = await webdriver<string>(`${session}/screenshot`);
  await Bun.write(path, Buffer.from(png, 'base64'));
}

async function liveDashInstall(name: string) {
  await start();
  await eventually(() => readPage<boolean>(`return !!document.querySelector('.settings-button');`), Boolean, 'QuickRef toolbar');
  await openDiscovery();
  await click('#docset-provider option[value=dash]');
  await key('#docset-filter', name);
  const snapshot = () => readPage<{ stage?: string; fraction: number; error?: string; installed: boolean }>(`
    const detail = document.querySelector('#discover-docsets .detail');
    return { stage: detail?.querySelector('.install-progress')?.dataset.stage,
      fraction: detail?.querySelector('progress')?.position ?? -1,
      error: document.querySelector('#discover-docsets [role=alert]')?.textContent,
      installed: !!detail?.querySelector('.success') };
  `);
  const checkState = async () => {
    const state = await snapshot();
    if (state.error) throw new Error(state.error);
    return state;
  };
  await eventually(async () => { await checkState(); return catalogNames(); }, (names) => names.includes(name), `${name} in the Dash catalog`, 90_000);
  const row = await readPage<number>(`return Array.from(document.querySelectorAll('.catalog-list .symbol-name')).findIndex(el => el.textContent === ${JSON.stringify(name)});`);
  await click(`.catalog-list li:nth-child(${row + 1}) button`);
  await eventually(async () => {
    await checkState();
    return readPage<boolean>(`return !!document.querySelector('#discover-docsets .detail .primary:enabled');`);
  }, Boolean, 'an installable Dash version', 90_000);
  const started = performance.now();
  let previous: string | undefined;
  let captured = false;
  await click('#discover-docsets .detail .primary');
  await eventually(async () => {
    const state = await checkState();
    if (state.stage !== previous) {
      previous = state.stage;
      console.log(`${name}: ${state.stage ?? (state.installed ? 'installed' : 'waiting')} at ${((performance.now() - started) / 1000).toFixed(1)}s`);
    }
    if (!captured && state.stage === 'downloading' && state.fraction >= 0.25 && state.fraction < 0.95) {
      captured = true;
      await capture(join(dirname(screenshot), 'quickref-dash-download.png'));
    }
    return state.installed;
  }, Boolean, `installed ${name}`, 600_000);
  await click('#discover-docsets .detail .primary');
  await eventually(browsedSymbols, (names) => names.length > 0, `indexed ${name} symbols`);
}

async function liveDocsets() {
  await start();
  await eventually(() => readPage<boolean>(`return !!document.querySelector('.settings-button');`), Boolean, 'QuickRef toolbar');
  const output = (name: string) => resolve('artifacts', `quickref-${name}.png`);
  const targets = [
    { name: 'Ruby on Rails', query: 'ruby', symbol: 'ActiveRecord::Persistence#save', fragment: 'method-i-save', screenshot: 'rails' },
    { name: 'Go', query: 'go', symbol: 'http.Get()', fragment: 'Get', screenshot: 'go' },
  ];
  for (const target of targets) {
    await openDiscovery();
    await key('#docset-filter', target.query);
    const alert = () => readPage<string | null>(`return document.querySelector('#discover-docsets [role=alert]')?.textContent ?? null;`);
    await eventually(async () => {
      const failure = await alert();
      if (failure) throw new Error(failure);
      return catalogNames();
    }, (names) => names.includes(target.name), `${target.name} in the live DevDocs catalog`, 90_000);
    const row = await readPage<number>(`return Array.from(document.querySelectorAll('.catalog-list .symbol-name')).findIndex(el => el.textContent === ${JSON.stringify(target.name)});`);
    await click(`.catalog-list li:nth-child(${row + 1}) button`);
    if (target.screenshot === 'rails') await capture(output('discovery'));
    await click('#discover-docsets .detail .primary');
    await eventually(async () => {
      const failure = await alert();
      if (failure) throw new Error(failure);
      return readPage<string>(`return document.querySelector('#discover-docsets .detail [role=status]')?.textContent;`);
    }, (message) => message?.startsWith(`Installed: ${target.name}`), `installed ${target.name}`, 240_000);
    if (target.screenshot === 'rails') await capture(output('downloaded'));
    await click('#discover-docsets .detail .primary');
    await eventually(browsedSymbols, (names) => names.length > 0, `indexed ${target.name} symbols in Settings`);
    await key(`${settingsDialog} .dialog-actions button:last-child`, '\uE00C');
    await openLiveSymbol(target);
    await capture(output(target.screenshot), true);
  }

  await stop();
  await start();
  await eventually(heading, Boolean, 'installed documentation restored on restart');
  for (const target of targets) await openLiveSymbol(target);
  console.log('Live DevDocs discovery, download, and reader passed for Rails and Go. Screenshots: artifacts/quickref-{discovery,downloaded,rails,go}.png');
}

async function openLiveSymbol(target: { symbol: string; fragment: string }) {
  await chord('\uE009', 'l');
  await key(searchInput, target.symbol);
  await eventually(options, (names) => names[0] === target.symbol, `search result for ${target.symbol}`);
  await key(searchInput, '\uE007');
  await eventually(heading, (name) => name === target.symbol, `opened ${target.symbol}`);
  await assertFragment(target.fragment);
}

try {
  await eventually(async () => {
    try { return (await webdriver<{ ready: boolean }>('/status')).ready; }
    catch { return false; }
  }, Boolean, 'WebKitWebDriver to start');
  if (liveDash) await liveDashInstall(liveDash);
  else if (live) await liveDocsets();
  else await offlineSmoke();
} finally {
  try { await stop(); }
  finally {
    driver.kill();
    await driver.exited;
    trap.stop(true);
    await rm(temporary, { recursive: true, force: true });
  }
}
