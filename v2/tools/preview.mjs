import { access } from 'node:fs/promises';
import { preview } from 'vite';

// A private port per process keeps tests and captures independent of npm run dev.
export async function startPreview() {
  await access('dist/index.html').catch(() => {
    throw new Error('No built game found. Run npm run build first.');
  });
  const server = await preview({
    logLevel: 'error',
    preview: { host: '127.0.0.1', port: 0 },
  });
  return { url: server.resolvedUrls.local[0], close: () => server.close() };
}
