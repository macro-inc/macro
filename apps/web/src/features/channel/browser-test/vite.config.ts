import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
const adapters = `${directory}/document-images`;
export default defineConfig({
  root: directory,
  cacheDir: `${directory}/.vite`,
  plugins: [
    tailwindcss(),
    solid(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}/tsconfig.json`] }),
  ],
  resolve: {
    dedupe: ['solid-js'],
    // The image-document page renders the real `Attachments` over these
    // stand-ins for its data; the request-to-join page imports none of them.
    alias: [
      {
        find: /^@queries\/preview$/,
        replacement: `${adapters}/preview-adapter.ts`,
      },
      {
        find: /^@queries\/storage\/binary-document$/,
        replacement: `${adapters}/binary-document-adapter.ts`,
      },
      {
        find: /^@core\/component\/ItemPreview$/,
        replacement: `${adapters}/chip-adapter.tsx`,
      },
    ],
  },
  server: { host: '127.0.0.1', strictPort: true },
});
