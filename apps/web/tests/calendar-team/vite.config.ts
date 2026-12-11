import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../vite.base';
import { fakeFlagPig } from '../flagpig-fake';

// Pin a synthetic local environment without loading developer credentials or hosted origins.
Object.assign(process.env, {
  MODE: 'development',
  VITE_LOCAL_SERVERS: 'ALL',
  VITE_LOCAL_BACKEND_ORIGIN: 'same-origin',
  VITE_ENABLE_BROWSER_OTEL: 'false',
});
export default defineConfig((env) =>
  mergeConfig(createAppViteConfig()(env), {
    envDir: import.meta.dirname,
    plugins: [
      fakeFlagPig({
        'disable-browser-turso-cache': true,
        'enable-calendar-team-sharing': true,
        'enable-calendar-team-ooo': true,
        'enable-graphql-calendar': false,
        'enable-in-app-tours': false,
      }),
    ],
    cacheDir: 'node_modules/.vite-calendar-team-browser',
    build: { outDir: '/tmp/calendar-team-browser-dist', sourcemap: false },
    preview: { host: '127.0.0.1', port: 3037, strictPort: true },
  })
);
