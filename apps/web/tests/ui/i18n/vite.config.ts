import { fileURLToPath } from 'node:url';
import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../../vite.base.ts';

const directory = fileURLToPath(new URL('.', import.meta.url));
const appConfig = createAppViteConfig();

// The app's config, with the dependency scan starting from this fixture: a
// cold dev server then bundles every dependency before the first load rather
// than re-bundling mid-load, which leaves the page on stale chunk URLs.
// mergeConfig appends arrays, so the app's own scan entries are dropped first.
export default defineConfig(async (env) => {
  const app = await appConfig(env);
  return mergeConfig(
    { ...app, optimizeDeps: { ...app.optimizeDeps, entries: [] } },
    {
      cacheDir: `${directory}.vite`,
      optimizeDeps: { entries: ['tests/ui/i18n/menus.html'] },
    }
  );
});
