import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarGridColumn } from '../../calendar-view/components/CalendarGridColumn';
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

/** As tall as the phone's floating bottom bar. */
const BOTTOM_BAR_HEIGHT = 84;

/** Where the grid goes, below the banners. */
function GridStandIn() {
  return <div data-testid="calendar-content" class="min-h-0 flex-1" />;
}

/**
 * A phone's calendar page: the workspace's grid column under a bottom bar
 * that floats over the column's end, as the app's does.
 */
function PhonePage() {
  return (
    <div class="flex h-dvh flex-col bg-page text-ink">
      <CalendarGridColumn syncing={false} data={undefined}>
        <GridStandIn />
      </CalendarGridColumn>
      <nav
        aria-label="Bottom bar"
        class="fixed inset-x-0 bottom-0 bg-surface"
        style={{ height: `${BOTTOM_BAR_HEIGHT}px` }}
      />
    </div>
  );
}

/**
 * The banners above the calendar grid, in the workspace's column, over the
 * real inbox and calendar queries. `?syncing` shows the first sync running;
 * `?phone` shows a phone's page.
 */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <Show
        when={params.has('phone')}
        fallback={
          <main class="w-[720px] bg-page py-2 text-ink">
            <CalendarGridColumn
              syncing={params.has('syncing')}
              data={undefined}
            >
              <GridStandIn />
            </CalendarGridColumn>
          </main>
        }
      >
        <PhonePage />
      </Show>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
