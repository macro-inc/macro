import { fileURLToPath } from 'node:url';
import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../../vite.base.ts';

const directory = fileURLToPath(new URL('.', import.meta.url));
const appConfig = createAppViteConfig();

/**
 * The real agent session block frame (`AgentBlockLayout` + `SidePanel.Layout` +
 * `ChangesSplit` + `ChatSessionInput` + `ConnectorsOutageNotice`) inside `ViewShell`
 * and `PreviewFrame`, on the app's Vite config with no module stubbing.
 */
export default defineConfig(async (env) =>
  mergeConfig(await appConfig(env), {
    cacheDir: `${directory}.vite`,
    optimizeDeps: { entries: ['tests/ui/agent-composer/index.html'] },
  })
);
