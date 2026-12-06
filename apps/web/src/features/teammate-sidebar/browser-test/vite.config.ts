import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin, type UserConfig } from 'vite';
import { createAppViteConfig } from '../../../../vite.base';

const directory = fileURLToPath(new URL('.', import.meta.url));
const src = fileURLToPath(new URL('../../../', import.meta.url));
const stub = (name: string) => `${directory}stubs/${name}`;

/**
 * What the panes read from a backend, by resolved file so relative imports
 * get it too: each stub re-exports the real module and replaces only what
 * would reach the network.
 */
const STUBBED_FILES: Record<string, string> = {
  [`${src}lib/core/context/user.ts`]: stub('user-context.ts'),
  [`${src}lib/core/context/channels.ts`]: stub('channels.ts'),
  [`${src}lib/core/user/displayName.ts`]: stub('display-name.ts'),
  [`${src}lib/queries/auth/use-query-account.ts`]: stub('use-query-account.ts'),
  [`${src}lib/queries/auth/account-scope.ts`]: stub('account-scope.ts'),
  [`${src}features/tasks-view/queries/use-tasks-query.ts`]:
    stub('use-tasks-query.ts'),
  [`${src}features/passwords/queries/agent-requests.ts`]:
    stub('agent-requests.ts'),
  [`${src}features/passwords/queries/vault-metadata.ts`]:
    stub('vault-metadata.ts'),
  [`${src}lib/queries/team-agents/activity.ts`]: stub('team-agent-activity.ts'),
  [`${src}lib/service-clients/service-storage/graphql-soup.ts`]:
    stub('graphql-soup.ts'),
  [`${src}features/agent-screen/route-views.tsx`]: stub('route-views.tsx'),
  [`${src}features/agent-screen/screen-user-action.ts`]: stub(
    'screen-user-action.ts'
  ),
  [`${src}features/teammate-sidebar/queries/harness-people-source.ts`]: stub(
    'harness-people-source.ts'
  ),
};

function stubFiles(): Plugin {
  return {
    name: 'teammate-sidebar-fixture-stub-files',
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
    name: 'teammate-sidebar-fixture-no-backend',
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
    cacheDir: 'node_modules/.vite-teammate-sidebar-tests',
    // Backend-free, so it can be previewed under any host (a tailnet name).
    server: { ...base.server, watch: null, allowedHosts: true as const },
  };
});
