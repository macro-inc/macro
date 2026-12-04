import { defineConfig, type Plugin, type UserConfig } from 'vite';
import { createAppViteConfig } from '../../../../vite.base';

/** Nothing here reaches a backend: the dev proxy answers every call with 404. */
function noBackend(): Plugin {
  return {
    name: 'agent-cards-fixture-no-backend',
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        if (!request.url?.startsWith('/__macro_dev/')) return next();
        response.statusCode = 404;
        response.setHeader('Content-Type', 'application/json');
        response.end('{}');
      });
    },
  };
}

// Keep browser fixture optimization independent of a running native preview.
export default defineConfig(async (environment) => {
  const base: UserConfig = await createAppViteConfig()(environment);
  return {
    ...base,
    plugins: [noBackend(), ...(base.plugins ?? [])],
    cacheDir: 'node_modules/.vite-agent-cards-tests',
    server: { ...base.server, watch: null },
  };
});
