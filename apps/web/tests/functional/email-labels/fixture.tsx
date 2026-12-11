import '../../../src/index.css';
import { useEmailLabelsDialog } from '@app/features/email-view/email-labels';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { disableBrowserTursoCache } from '@core/constant/featureFlags';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { initializeGraphqlSoupCache } from '@service-storage/graphql-soup';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, ImperativeDialogHost } from '@ui';
import { render } from 'solid-js/web';

// The ids the spec's stubbed email service and GraphQL answer for.
const VIEWER = 'macro|viewer@example.com';
const LINK_ID = '01a2f000-0000-7000-8000-000000000001';
const THREAD_ID = '01a2f000-0000-7000-8000-000000000002';

// The dialog reads and writes through the network, as with no local cache.
disableBrowserTursoCache.override = true;
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER,
  authenticated: true,
});

function Fixture() {
  const labels = useEmailLabelsDialog();
  return (
    <main class="flex min-h-screen gap-2 bg-panel p-6 text-ink">
      <Button variant="secondary" data-outside>
        Outside
      </Button>
      <Button
        variant="secondary"
        onClick={() => labels.open({ linkId: LINK_ID })}
      >
        Manage labels
      </Button>
      <Button
        variant="secondary"
        onClick={() => labels.open({ linkId: LINK_ID, threadId: THREAD_ID })}
      >
        Conversation labels
      </Button>
      <ImperativeDialogHost />
      <ToastRegion />
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root');
await initializeGraphqlSoupCache();
render(
  () => (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <EmailLinksContextProvider>
          <Fixture />
        </EmailLinksContextProvider>
      </UserContextProvider>
    </QueryClientProvider>
  ),
  root
);
