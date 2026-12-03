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
import { VIEWER_ID } from './stubs/user-context';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
// Account-scoped reads (the viewer's inboxes) check the signed-in identity.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

const ROUTER = {
  navigate: async () => ({ status: 'committed' }),
} as unknown as SplitRouter;

/**
 * The phone calendar sidebar's Booking links over the real booking page,
 * calendar list and inbox queries.
 */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <SplitRouterProvider router={ROUTER}>
        <main class="w-80 bg-menu p-2 text-ink">
          <MobileCalendarBookingLinksSection />
        </main>
      </SplitRouterProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
