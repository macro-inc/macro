import { fileURLToPath } from 'node:url';
import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../../vite.base.ts';

const directory = fileURLToPath(new URL('.', import.meta.url));
const appConfig = createAppViteConfig();

// The app's config, with the dependency scan starting from this fixture so a
// cold dev server bundles every dependency before the first load.
// mergeConfig appends arrays, so the app's own scan entries are dropped first.
export default defineConfig(async (env) => {
  const app = await appConfig(env);
  return mergeConfig(
    { ...app, optimizeDeps: { ...app.optimizeDeps, entries: [] } },
    {
      cacheDir: `${directory}.vite`,
      optimizeDeps: {
        entries: [
          'tests/ui/database/grid.html',
          'tests/ui/database/import-plan-row.html',
          'tests/ui/database/timeline.html',
          'tests/ui/database/toolbar.html',
        ],
      },
    }
  );
});
