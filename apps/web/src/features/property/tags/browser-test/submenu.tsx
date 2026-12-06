// The tag submenu in a real menu, under a boundary that stands for the view
// the menu opened from. Production queries, cache and writes run; the test
// answers their HTTP requests.
import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { UserContextProvider } from '@core/context/user';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Dropdown } from '@ui';
import { ImperativeDialogHost } from '@ui/components/ImperativeDialog';
import { Suspense } from 'solid-js';
import { render } from 'solid-js/web';
import { EntityTagSubmenu } from '../EntityTagSubmenu';
import { DOCUMENT_ID, VIEWER_ID } from './submenu-data';

queryClient.setDefaultOptions({ queries: { retry: false } });
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
  permissions: [],
});

function View() {
  return (
    <main class="p-8">
      <h1>Plan the offsite</h1>
      <Dropdown>
        <Dropdown.Trigger>File actions</Dropdown.Trigger>
        <Dropdown.Content>
          <EntityTagSubmenu
            entity={{
              type: 'document',
              id: DOCUMENT_ID,
              name: 'Plan the offsite',
              ownerId: VIEWER_ID,
              fileType: 'md',
            }}
          />
          <Dropdown.Item>Copy link</Dropdown.Item>
        </Dropdown.Content>
      </Dropdown>
    </main>
  );
}

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <Suspense fallback={<p>The view is loading</p>}>
              <View />
            </Suspense>
            <ImperativeDialogHost />
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
