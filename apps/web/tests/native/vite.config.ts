import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../vite.base';
import { fakeFlagPig } from '../flagpig-fake';
import { NATIVE_FLAGS } from './fixtures/flags';

export default defineConfig((env) =>
  mergeConfig(createAppViteConfig()(env), {
    // Never load the developer's .env (tokens, hosted origins, feature overrides).
    envDir: import.meta.dirname,
    // Seeds the flags the fixture server serves at `/flagpig`.
    plugins: [fakeFlagPig(NATIVE_FLAGS)],
    cacheDir: 'node_modules/.vite-native-e2e',
    server: { host: '127.0.0.1', port: 3009, strictPort: true },
  })
);
