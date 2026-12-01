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
  // The charts page imports the renderer lazily; scan it up front so its
  // dependencies never re-optimize (and reload the page) mid-test.
  optimizeDeps: {
    entries: ['index.html', 'charts.tsx', 'views.html'],
    rolldownOptions: { transform: { target: 'esnext' } },
    exclude: ['loro-crdt'],
  },
  resolve: {
    dedupe: ['solid-js'],
  },
  server: { host: '127.0.0.1', strictPort: true },
});
