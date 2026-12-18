import { createServer } from 'vite';

// The dev binary loads the current UI from Vite, not from embedded assets.
const vite = await createServer();
try {
  await vite.listen();
  await import('./desktop-smoke');
} finally {
  await vite.close();
}
