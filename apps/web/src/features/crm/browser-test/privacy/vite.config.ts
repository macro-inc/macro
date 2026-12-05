import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import tailwind from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';
import solidPlugin from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';
import { sandboxedFrameBundle } from '../../../../../scripts/sandboxed-frame-bundle';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../../', import.meta.url));
const workspaceDirectory = fileURLToPath(
  new URL('../../../../../../../', import.meta.url)
);

// Pane loading is outside this fixture; retain the real split manager/router.
// The removal settings entry reads the same stand-in context as the views.
function navigationStandIns(): Plugin {
  return {
    name: 'privacy-navigation-stand-ins',
    enforce: 'pre',
    resolveId(source, importer) {
      if (source.endsWith('componentRegistry'))
        return `${directory}/navigation-stand-ins.tsx`;
      if (
        source.endsWith('internal/BlockLoader') ||
        source.endsWith('internal/BlockEffectRunner')
      )
        return `${directory}/navigation-stand-ins.tsx`;
      if (
        source === './context/crm-context' &&
        importer?.endsWith('/crm/mailbox-removal-settings.tsx')
      )
        return join(directory, 'preview-adapters.ts');
    },
  };
}

export default defineConfig({
  root: directory,
  cacheDir: `${directory}/.vite`,
  plugins: [
    navigationStandIns(),
    solidPlugin(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}/tsconfig.json`] }),
    tailwind(),
    sandboxedFrameBundle({ root: webDirectory, minify: false }),
  ],
  resolve: {
    dedupe: ['solid-js'],
    alias: [
      ...[
        '@app/lib/analytics/posthog',
        '@queries/team/teams',
        '@core/context/user',
        '@core/component/Toast/Toast',
        '@service-storage/crm-email-privacy',
        '@service-storage/crm-access-authority',
      ].map((find) => ({
        find,
        replacement: `${directory}/preview-adapters.ts`,
      })),
      {
        find: '../context/crm-context',
        replacement: `${directory}/preview-adapters.ts`,
      },
    ],
  },
  optimizeDeps: { rolldownOptions: { transform: { target: 'esnext' } } },
  server: {
    host: '127.0.0.1',
    strictPort: true,
    fs: { allow: [workspaceDirectory] },
  },
});
