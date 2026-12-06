import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin, type UserConfig } from 'vite';
import { createAppViteConfig } from '../../../../vite.base';

const directory = fileURLToPath(new URL('.', import.meta.url));
const src = fileURLToPath(new URL('../../../', import.meta.url));
const stub = (name: string) => `${directory}stubs/${name}`;

/**
 * What the video's support link reads from the app, by resolved file so
 * relative imports get it too: each stub re-exports the real module and
 * replaces only the hook that needs the app's providers.
 */
const STUBBED_FILES: Record<string, string> = {
  [`${src}lib/core/context/user.ts`]: stub('user-context.ts'),
  [`${src}lib/core/context/channels.ts`]: stub('channels.ts'),
};

function stubFiles(): Plugin {
  return {
    name: 'tutorial-fixture-stub-files',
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

// Keep browser fixture optimization independent of a running native preview.
export default defineConfig(async (environment) => {
  const base: UserConfig = await createAppViteConfig()(environment);
  return {
    ...base,
    plugins: [stubFiles(), ...(base.plugins ?? [])],
    cacheDir: 'node_modules/.vite-tutorial-tests',
    server: { ...base.server, watch: null },
  };
});
