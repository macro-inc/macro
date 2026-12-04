import '@fontsource-variable/inter';
import '../../../index.css';
import { CalendarDraftComposer } from '@core/component/AI/component/tool/calendar/DraftComposer';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { handleRefreshCalendar } from '@queries/calendar/sync';
import { queryClient } from '@queries/client';
import type { CreateCalendarEvent } from '@service-cognition/generated/tools/types';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { VIEWER_ID } from './stubs/user-context';

declare global {
  interface Window {
    calendarFixture: {
      /** Hands the app a `refresh_calendar` frame, as its socket does. */
      refreshCalendar: (payload: unknown) => void;
    };
  }
}
window.calendarFixture = { refreshCalendar: handleRefreshCalendar };
document.documentElement.dataset.touchDevice = String(isTouchDevice());
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

/**
 * An agent's drafted event, noon to one on 2 January 2030, in the real draft
 * composer over the real calendar and inbox queries. `?calendar=<id>` is the
 * calendar the agent asked for.
 */
const DRAFT = {
  title: 'Customer demo',
  calendarId: new URLSearchParams(location.search).get('calendar') ?? undefined,
  time: {
    kind: 'timed',
    startsAt: '2030-01-02T17:00:00Z',
    endsAt: '2030-01-02T18:00:00Z',
    timeZone: 'America/New_York',
  },
} as CreateCalendarEvent;

function Fixture() {
  return (
    <main class="flex h-dvh flex-col bg-page p-4 text-ink">
      <section
        aria-label="Agent draft"
        class="portal-scope relative w-160 max-w-full"
      >
        <CalendarDraftComposer
          initialData={DRAFT}
          previewKey="fixture"
          showPreview={false}
          sink={{
            canAct: () => true,
            lockedNotice: () => undefined,
            onExecute: async () => true,
            onReject: async () => true,
          }}
        />
      </section>
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Fixture />
      </QueryClientProvider>
    ),
    root
  );
