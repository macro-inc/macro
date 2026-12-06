import { fileURLToPath } from 'node:url';
import tailwind from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import solidPlugin from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
const workspaceDirectory = fileURLToPath(
  new URL('../../../../../../', import.meta.url)
);

/**
 * The real Time sheet, desktop pill and panel, and B's typed line, over a
 * task's entries and planned sessions held in memory. The app's pill runs over
 * the fixture's adapters (`app-adapters.tsx`).
 */
export default defineConfig({
  root: directory,
  cacheDir: `${directory}/.vite`,
  plugins: [
    solidPlugin(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}/tsconfig.json`] }),
    tailwind(),
  ],
  resolve: {
    dedupe: ['solid-js'],
    alias: [
      { find: 'loro-crdt', replacement: 'loro-crdt/base64' },
      {
        find: /^.*\/primitives\/create-task-time$/,
        replacement: `${directory}/task-time-adapter.ts`,
      },
      {
        find: /^.*\/primitives\/create-task-planning$/,
        replacement: `${directory}/planning-adapter.ts`,
      },
      ...[
        /^.*\/time-tracking-provider$/,
        /^.*\/entry-person$/,
        /^.*\/task-timer-count$/,
        /^@app\/lib\/analytics\/posthog$/,
      ].map((find) => ({ find, replacement: `${directory}/app-adapters.tsx` })),
    ],
  },
  optimizeDeps: { rolldownOptions: { transform: { target: 'esnext' } } },
  server: {
    host: '127.0.0.1',
    strictPort: true,
    fs: { allow: [workspaceDirectory] },
  },
});
