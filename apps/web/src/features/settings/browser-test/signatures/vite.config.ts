import { fileURLToPath } from 'node:url';
import tailwind from '@tailwindcss/vite';
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';
import { sandboxedFrameBundle } from '../../../../../scripts/sandboxed-frame-bundle';

const directory = fileURLToPath(new URL('.', import.meta.url));
const web = fileURLToPath(new URL('../../../../../', import.meta.url));
const workspace = fileURLToPath(
  new URL('../../../../../../../', import.meta.url)
);
const boundary = `${directory}/services.ts`;

export default defineConfig({
  root: directory,
  cacheDir: `${directory}/.vite`,
  plugins: [
    {
      name: 'signature-fixture-services',
      enforce: 'pre',
      resolveId(source, importer) {
        if (
          [
            '@core/component/Toast/Toast',
            '@queries/email/link',
            '@queries/client',
            '@core/context/user',
            '@service-email/client',
            '@core/util/uploadFile',
          ].includes(source)
        )
          return boundary;
        if (
          source === '../client' &&
          (importer?.endsWith('/queries/auth/account-scope.ts') ||
            importer?.endsWith('/queries/channel/directory.ts'))
        )
          return boundary;
        if (
          source === '@service-storage/client' &&
          importer?.endsWith('/queries/channel/channels.ts')
        )
          return boundary;
        if (
          importer?.endsWith('/queries/email/settings.ts') &&
          ['./link', './mail-accounts'].includes(source)
        )
          return boundary;
      },
    },
    solid(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${web}/tsconfig.json`] }),
    tailwind(),
    sandboxedFrameBundle({ root: web, minify: false }),
  ],
  // A late Quill optimization reloads the page when the rich-text editor opens.
  optimizeDeps: { include: ['quill'] },
  resolve: { dedupe: ['solid-js'] },
  server: {
    host: '127.0.0.1',
    port: 3098,
    strictPort: true,
    fs: { allow: [workspace] },
  },
});
