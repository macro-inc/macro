import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
export default defineConfig({
  root: directory,
  plugins: [
    tailwindcss(),
    solid(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}/tsconfig.json`] }),
  ],
  // The charts and messages pages import app modules lazily; scan them up front so their
  // dependencies never re-optimize (and reload the page) mid-test.
  optimizeDeps: {
    entries: ['index.html', 'charts.tsx', 'messages.tsx'],
    rolldownOptions: { transform: { target: 'esnext' } },
    exclude: ['loro-crdt'],
  },
  resolve: {
    dedupe: ['solid-js'],
  },
  server: { host: '127.0.0.1', strictPort: true },
});
