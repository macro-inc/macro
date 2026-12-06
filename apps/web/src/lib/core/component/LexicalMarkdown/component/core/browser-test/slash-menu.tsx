import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { ImperativeDialogHost } from '@ui';
import { render } from 'solid-js/web';
import { buildConfig } from '../../../builder/MarkdownConfigBuilder';
import { MarkdownShell } from '../../../builder/MarkdownShell';
import { initializeLexical } from '../../../init';
import { emptyLineHintPlugin } from '../../../plugins/empty-line-hint/emptyLineHintPlugin';

initializeLexical();

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  email: 'viewer@example.com',
});

const DOCUMENT = 'Notes';

function Fixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  const editor = buildConfig('markdown')
    .namespace('slash-menu-document')
    .withActions()
    .withCode({ promptBlocks: true })
    .use(emptyLineHintPlugin());
  return (
    <main class="h-dvh overflow-y-auto p-6 bg-page text-ink max-w-2xl">
      <section data-testid="document">
        <MarkdownShell
          config={editor}
          initialValue={DOCUMENT}
          ariaLabel="Document"
        />
      </section>
    </main>
  );
}

render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <Fixture />
            <ImperativeDialogHost />
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  document.getElementById('root')!
);
