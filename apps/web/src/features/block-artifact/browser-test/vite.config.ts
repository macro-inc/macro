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

/** The desktop Artifacts page over artifacts held in memory. */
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
    // Card pictures come from the fixture, not the storage service.
    alias: [
      {
        find: /^\.\.\/queries\/preview$/,
        replacement: `${directory}/preview-stub.ts`,
      },
    ],
  },
  server: {
    host: '127.0.0.1',
    port: 3031,
    strictPort: true,
    fs: { allow: [workspaceDirectory] },
  },
});
