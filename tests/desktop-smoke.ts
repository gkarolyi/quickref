import { resolve } from 'node:path';
import { eventually } from './support';

type Session = { sessionId: string };
type Element = { 'element-6066-11e4-a52e-4f735466cecf': string };

function availablePort() {
  const socket = Bun.listen({ hostname: '127.0.0.1', port: 0, socket: { data() {} } });
  return socket;
}

const listener = availablePort();
const nativeListener = availablePort();
const port = listener.port;
const nativePort = nativeListener.port;
listener.stop();
nativeListener.stop();
const origin = `http://127.0.0.1:${port}`;
const app = resolve(process.argv[2] ?? 'target/debug/quickref');
const screenshot = resolve(process.env.QUICKREF_SCREENSHOT ?? 'artifacts/quickref.png');
const driver = Bun.spawn(['tauri-driver', '--port', String(port), '--native-port', String(nativePort)], {
  stdout: 'inherit', stderr: 'inherit',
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
try {
  await eventually(async () => {
    try { return (await webdriver<{ ready: boolean }>('/status')).ready; }
    catch { return false; }
  }, Boolean, 'WebKitWebDriver to start');

  const { sessionId } = await webdriver<Session>('/session', 'POST', {
    capabilities: { alwaysMatch: { 'tauri:options': { application: app } } },
  });
  session = `/session/${sessionId}`;
  const readPage = <T>(script: string) => webdriver<T>(`${session}/execute/sync`, 'POST', { script, args: [] });
  const current = `document.querySelector('.doc-section[data-current="true"]')`;
  await eventually(() => readPage<string>(`return ${current}?.id`),
    (value) => value === 'doc-python-enumerate', 'the default page loaded via Tauri IPC');

  await webdriver(`${session}/actions`, 'POST', { actions: [{ type: 'key', id: 'keyboard', actions: [
    { type: 'keyDown', value: '\uE009' }, { type: 'keyDown', value: 'l' },
    { type: 'keyUp', value: 'l' }, { type: 'keyUp', value: '\uE009' },
  ] }] });
  await eventually(() => readPage<boolean>(`return document.activeElement === document.querySelector('input')`),
    Boolean, 'Ctrl+L to focus search');

  const input = await webdriver<Element>(`${session}/element`, 'POST', { using: 'css selector', value: 'input' });
  const inputPath = `${session}/element/${input['element-6066-11e4-a52e-4f735466cecf']}/value`;
  await webdriver(inputPath, 'POST', { text: 'rust:filter' });
  await eventually(() => readPage<string[]>(`return Array.from(document.querySelectorAll('[role=option]'), el => el.id)`),
    (ids) => ids.length === 2 && ids[0] === 'result-rust-filter', 'the scoped results from Rust');
  await webdriver(inputPath, 'POST', { text: '\uE007' });
  await eventually(() => readPage<boolean>(`return ${current}?.id === 'doc-rust-filter' && ${current}.getBoundingClientRect().top < 85 && document.activeElement.id === 'reader'`),
    Boolean, 'the reader to focus and jump to the Rust symbol');

  // WebKit's screenshot can lag behind DOM updates; wait for a frame to be painted.
  await webdriver(`${session}/execute/async`, 'POST', {
    script: 'const done = arguments[arguments.length - 1]; requestAnimationFrame(() => requestAnimationFrame(() => done()));',
    args: [],
  });
  const png = await webdriver<string>(`${session}/screenshot`);
  await Bun.write(screenshot, Buffer.from(png, 'base64'));
  console.log(`Desktop smoke passed. Screenshot: ${screenshot}`);
} finally {
  try { if (session) await webdriver(session, 'DELETE'); }
  finally { driver.kill(); await driver.exited; }
}
