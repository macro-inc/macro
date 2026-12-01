import { defineConfig, type UserConfig } from 'vite';
import routines from '../vite.config';

// The routines fixtures' app config, with its own optimized-module cache and
// no file watcher: the suite serves the fixture as it stands.
export default defineConfig(async (environment) => {
  const base: UserConfig = await routines(environment);
  return {
    ...base,
    server: { ...base.server, watch: null },
    cacheDir: 'node_modules/.vite-routine-usage-tests',
  };
});
