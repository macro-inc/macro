import { fileURLToPath } from 'node:url';
import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../../vite.base.ts';

const directory = fileURLToPath(new URL('.', import.meta.url));
const appConfig = createAppViteConfig();

/**
 * The real local runtime setup dialog and panel over a scripted runtime, on
 * the app's config; the dependency scan starts from this fixture so a cold
 * dev server bundles every dependency before the first load.
 */
export default defineConfig(async (env) =>
  mergeConfig(await appConfig(env), {
    cacheDir: `${directory}.vite`,
    optimizeDeps: { entries: ['tests/ui/local-runtime/index.html'] },
  })
);
