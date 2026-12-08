import '@fontsource-variable/inter';
import '../../../index.css';
import type { SplitRouter } from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { MobileCalendarBookingLinksSection } from '../../calendar-view/views/mobile/booking-links-section';
import { useLoadedBookingAccounts } from '../../scheduling/queries/booking-accounts';
import { VIEWER_ID } from './stubs/user-context';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
// Account-scoped reads (the viewer's inboxes) check the signed-in identity.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

/** Where the section sent the viewer, read by tests as `__navigations`. */
const NAVIGATIONS: { route: string; search: unknown }[] = [];
Object.assign(window, { __navigations: NAVIGATIONS });

const ROUTER = {
  navigate: async (
    to: { route: { id: string } },
    options: { search?: unknown }
  ) => {
    NAVIGATIONS.push({ route: to.route.id, search: options.search });
    return { status: 'committed' };
  },
} as unknown as SplitRouter;

/**
 * The phone calendar sidebar's Booking links over the real booking page,
 * calendar list and inbox queries. `data-calendars-read` says when the
 * section knows whether a calendar can take bookings, so a test can check
 * what it leaves out.
 */
function Section() {
  const accounts = useLoadedBookingAccounts();
  return (
    <main
      class="w-80 bg-menu p-2 text-ink"
      data-calendars-read={String(accounts() !== undefined)}
    >
      <MobileCalendarBookingLinksSection />
    </main>
  );
}

function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <SplitRouterProvider router={ROUTER}>
        <Section />
      </SplitRouterProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
