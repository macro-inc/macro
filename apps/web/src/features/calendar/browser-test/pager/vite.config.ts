import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import wasm from 'vite-plugin-wasm';
import tsconfigPaths from 'vite-tsconfig-paths';
import { shellStubs } from '../stub-plugin';
import { EMPTY_COMPONENTS, STUBS } from '../vite.config';

const directory = fileURLToPath(new URL('.', import.meta.url));
const fixturesDirectory = fileURLToPath(new URL('..', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../../', import.meta.url));
const workspaceDirectory = fileURLToPath(
  new URL('../../../../../../../', import.meta.url)
);
const PAGER_CONTEXT = `${webDirectory}src/features/calendar/components/CalendarPagerContext.tsx`;

/**
 * The calendar fixtures' shell around the real pager, which the other
 * calendar pages replace with a stand-in.
 */
export default defineConfig({
  root: directory,
  cacheDir: `${directory}.vite`,
  plugins: [
    shellStubs({
      stubDirectory: `${fixturesDirectory}stubs/`,
      stubs: Object.fromEntries(
        Object.entries(STUBS).filter(([path]) => path !== PAGER_CONTEXT)
      ),
      emptyComponents: EMPTY_COMPONENTS,
    }),
    tailwindcss(),
    wasm(),
    solid(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}tsconfig.json`] }),
  ],
  resolve: { dedupe: ['solid-js'] },
  optimizeDeps: {
    entries: ['index.html'],
    esbuildOptions: { target: 'esnext' },
  },
  server: {
    host: '127.0.0.1',
    strictPort: true,
    fs: { allow: [workspaceDirectory] },
  },
});
