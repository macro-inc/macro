import '@fontsource-variable/inter';
import '@app/index.css';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { Permissions } from '@core/component/SharePermissions';
import { ShareModal } from '@core/component/TopBar/ShareButton';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type { QuickAccessContextValue } from '@core/context/quickAccess/types';
import type { ChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { invalidateSharePermissions } from '@queries/share/share-permissions';
import { Route, Router } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, ImperativeDialogHost } from '@ui';
import { createSignal, Suspense } from 'solid-js';
import { render } from 'solid-js/web';
import { UserContextProvider } from '../../context/user';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';
queryClient.setDefaultOptions({ queries: { retry: false } });
window.addEventListener('call-sharing-refetch', invalidateSharePermissions);
const emptyQuickAccess: QuickAccessContextValue = {
  interactionForUser: () => undefined,
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  useList: () => ({
    items: () => [],
    totalCount: () => 0,
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
  }),
};
const directory: ChannelDirectory = {
  channels: () => [],
  complete: () => true,
  lookup: () => ({ status: 'missing' }),
  readComplete: async () => [],
  failed: () => false,
  retry: () => {},
  recordView: () => {},
  viewsCurrent: () => true,
  removalsCurrent: () => true,
};
function Fixture() {
  const [open, setOpen] = createSignal(false);
  return (
    <AnalyticsContextProvider>
      <QueryClientProvider client={queryClient}>
        <UserContextProvider>
          <ChannelDirectoryProvider directory={directory}>
            <QuickAccessContextProvider value={emptyQuickAccess}>
              <Button onClick={() => setOpen(true)}>Open call sharing</Button>
              <Suspense fallback={<p>Loading call sharing</p>}>
                <ShareModal
                  id="00000000-0000-4000-8000-000000000100"
                  name="Planning call"
                  owner="macro|viewer@example.com"
                  itemType="call"
                  blockAlias="call"
                  userPermissions={Permissions.OWNER}
                  open={open()}
                  onOpenChange={setOpen}
                />
              </Suspense>
              <ImperativeDialogHost />
            </QuickAccessContextProvider>
          </ChannelDirectoryProvider>
        </UserContextProvider>
      </QueryClientProvider>
    </AnalyticsContextProvider>
  );
}
const root = document.getElementById('root');
if (root)
  render(
    () => (
      <Router>
        <Route path="/" component={Fixture} />
      </Router>
    ),
    root
  );
