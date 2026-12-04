import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { SetupBanner } from '../../calendar-view/components/SetupStatus';
import { SyncStatus } from '../../calendar-view/components/SyncStatus';
import { RangeUnavailableBanner } from '../components/RangeUnavailableBanner';
import { provideCalendarNavigation } from './stubs/calendar-contexts';
import { VIEWER_ID } from './stubs/user-context';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
// Account-scoped reads (the viewer's inboxes) check the signed-in identity.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

const params = new URLSearchParams(location.search);

/** This week, or with `?range=later` a week five years out, past what the calendar holds. */
function visibleRange() {
  const start = new Date();
  if (params.get('range') === 'later') {
    start.setFullYear(start.getFullYear() + 5);
  }
  const end = new Date(start);
  end.setDate(end.getDate() + 7);
  return { start, end };
}

provideCalendarNavigation({ visibleRange });

/**
 * The banners above the calendar grid, in the workspace's order, over the
 * real inbox and calendar queries. `?syncing` shows the first sync running.
 */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <main class="w-[720px] bg-page py-2 text-ink">
        <SyncStatus syncing={params.has('syncing')} />
        <RangeUnavailableBanner />
        <SetupBanner data={undefined} />
      </main>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
