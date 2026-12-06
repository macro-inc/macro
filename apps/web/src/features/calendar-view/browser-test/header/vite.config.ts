import { fileURLToPath } from 'node:url';
import tailwind from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';
import solidPlugin from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';
import { sandboxedFrameBundle } from '../../../../../scripts/sandboxed-frame-bundle.ts';
import { CALENDAR_HEADER_BROWSER_PORT } from './port.ts';

const directory = fileURLToPath(new URL('.', import.meta.url));
const sourceDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../../', import.meta.url));
const workspaceDirectory = fileURLToPath(
  new URL('../../../../../../../', import.meta.url)
);

// Each module the header and its Search read app state through, and the
// stand-in that answers instead. A stand-in re-exports the rest of its module.
const STUBS: Record<string, string> = {
  'components/view-shell/index.ts': 'view-shell.tsx',
  'lib/split-router/index.ts': 'split-router.ts',
  'components/app/split-layout/layoutUtils.ts': 'layout-utils.ts',
  'features/calendar/hooks/use-calendar-hotkeys.ts': 'calendar-hotkeys.ts',
  'features/calendar/hooks/use-calendar-ui-flag.ts': 'calendar-ui-flag.ts',
  'features/calendar/components/CalendarViewContext.tsx':
    'calendar-view-context.ts',
  'features/calendar/hooks/use-calendar-occurrence-data.ts':
    'calendar-occurrence-data.ts',
  'features/calendar-view/components/use-open-event-composer.ts':
    'open-event-composer.ts',
  'lib/queries/soup/search.ts': 'soup-search.ts',
  'lib/queries/calendar/mention-preview.ts': 'calendar-mention-preview.ts',
  'lib/core/context/user.ts': 'user-context.ts',
  'lib/analytics/posthog.tsx': 'posthog.tsx',
  'features/calendar-time-zone/calendar-time-zone.tsx': 'calendar-time-zone.ts',
};
const stubFor = new Map(
  Object.entries(STUBS).map(([real, stub]) => [
    `${sourceDirectory}${real}`,
    `${directory}stubs/${stub}`,
  ])
);
const stubFiles = new Set(stubFor.values());

function headerStubs(): Plugin {
  return {
    name: 'calendar-header-stubs',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      if (!importer || stubFiles.has(importer.split('?')[0] ?? '')) return null;
      const resolved = await this.resolve(source, importer, {
        ...options,
        skipSelf: true,
      });
      if (!resolved) return null;
      const stub = stubFor.get(resolved.id.split('?')[0] ?? '');
      return stub ?? resolved;
    },
  };
}

/** The real desktop calendar header, over stand-in navigation and flags. */
export default defineConfig({
  root: directory,
  cacheDir: `${directory}/.vite`,
  plugins: [
    headerStubs(),
    solidPlugin(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}/tsconfig.json`] }),
    tailwind(),
    sandboxedFrameBundle({ root: webDirectory, minify: false }),
  ],
  resolve: { dedupe: ['solid-js'] },
  server: {
    host: '127.0.0.1',
    port: CALENDAR_HEADER_BROWSER_PORT,
    strictPort: true,
    fs: { allow: [workspaceDirectory] },
  },
});
