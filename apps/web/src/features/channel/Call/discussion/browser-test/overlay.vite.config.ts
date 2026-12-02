import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { defineConfig, type UserConfig } from 'vite';
import { createAppViteConfig } from '../../../../../../vite.base';

const mock = fileURLToPath(
  new URL('./call-overlay-state.tsx', import.meta.url)
);
const baselineOverlay = fileURLToPath(
  new URL('../../__main_CallOverlay.tsx', import.meta.url)
);
const baselinePanel = fileURLToPath(
  new URL('../../chat/components/__main_CallChatPanel.tsx', import.meta.url)
);
export default defineConfig(async (env) => {
  const base = await createAppViteConfig()(env);
  const config: UserConfig = {
    ...base,
    plugins: [
      {
        name: 'call-fixture-boundaries',
        enforce: 'pre',
        resolveId(id, importer) {
          if (id === 'virtual:baseline-call-overlay') return baselineOverlay;
          if (
            importer === baselineOverlay &&
            id === './chat/components/CallChatPanel'
          )
            return baselinePanel;
          if (!importer) return;
          if (
            importer.includes('/features/channel/Call/') &&
            /(?:^|\/)(CallContext|use-toggle-share-with-team|use-active-call-recording)$/.test(
              id
            )
          )
            return mock;
          if (
            importer.endsWith('/agent-work/views/call-work.tsx') &&
            (id === '@app/lib/analytics/posthog' ||
              id === '@service-storage/graphql-soup')
          )
            return mock;
        },
        load(id) {
          const path =
            id === baselineOverlay
              ? 'CallOverlay.tsx'
              : id === baselinePanel
                ? 'chat/components/CallChatPanel.tsx'
                : undefined;
          if (path)
            return execFileSync(
              'git',
              [
                'show',
                `origin/main:apps/web/src/features/channel/Call/${path}`,
              ],
              { encoding: 'utf8' }
            ).replace(
              '} = createCallStage({',
              '} = createCallStage({ pin: callCtx.pin,'
            );
        },
      },
      ...(base.plugins ?? []),
    ],
  };
  return config;
});
