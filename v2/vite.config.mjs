import { execFile } from 'node:child_process';
import { resolve } from 'node:path';
import { promisify } from 'node:util';
import { defineConfig } from 'vite';

const run = promisify(execFile);
const badge = '../assets/ui/apple-touch-icon.png';
let build = Promise.resolve();

export default defineConfig({
  base: './',
  server: {
    watch: {
      ignored: ['**/sim/target/**', '**/pkg/**', '**/captures/**', '**/public/art/**', '**/public/mark.png'],
    },
  },
  plugins: [{
    name: 'station-assets',
    async config(_, { isPreview }) {
      if (!isPreview) await run(process.execPath, ['tools/art.mjs']);
    },
    configureServer(server) {
      server.watcher.add(resolve(badge));
    },
    async hotUpdate({ file }) {
      if (this.environment.name !== 'client') return;
      const simulation = /\/sim\/(?:.*\.rs|Cargo\.(?:toml|lock))$/.test(file);
      const artwork = /\/art\/[^/]+\.png$/.test(file) || file === resolve(badge);
      if (!simulation && !artwork) return;
      // Serialize generated files and recover on the next edit after a build error.
      const script = simulation ? 'tools/wasm.mjs' : 'tools/art.mjs';
      build = build.catch(() => {}).then(() => run(process.execPath, [script]));
      await build;
      this.environment.moduleGraph.invalidateAll();
      this.environment.hot.send({ type: 'full-reload' });
      return [];
    },
  }],
});
