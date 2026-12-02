import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin, type UserConfig } from 'vite';
import { createAppViteConfig } from '../../../../../vite.base';

const directory = fileURLToPath(new URL('.', import.meta.url));
const src = fileURLToPath(new URL('../../../../', import.meta.url));
const stub = (name: string) => `${directory}stubs/${name}`;

/**
 * What the section reads from a backend or the Chat view, by resolved file so relative imports
 * get it too: each stub re-exports the real module and replaces only what
 * would reach the network.
 */
const STUBBED_FILES: Record<string, string> = {
  [`${src}lib/core/context/user.ts`]: stub('user-context.ts'),
  [`${src}lib/core/context/channels.ts`]: stub('channels.ts'),
  [`${src}features/channels-view/channels-view-context.tsx`]: stub(
    'channels-view-context.ts'
  ),
};

function stubFiles(): Plugin {
  return {
    name: 'teammate-agents-fixture-stub-files',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      if (importer?.startsWith(`${directory}stubs/`)) return null;
      const resolved = await this.resolve(source, importer, {
        ...options,
        skipSelf: true,
      });
      return resolved ? (STUBBED_FILES[resolved.id] ?? null) : null;
    },
  };
}

/** Nothing here reaches a backend: the dev proxy answers every call with 404. */
function noBackend(): Plugin {
  return {
    name: 'teammate-agents-fixture-no-backend',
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
    plugins: [stubFiles(), noBackend(), ...(base.plugins ?? [])],
    cacheDir: 'node_modules/.vite-teammate-agents-tests',
    server: { ...base.server, watch: null },
  };
});
