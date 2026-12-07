import '@fontsource-variable/inter';
import '../../../index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { CalendarDraftComposer } from '@core/component/AI/component/tool/calendar/DraftComposer';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { handleRefreshCalendar } from '@queries/calendar/sync';
import { staticChannelDirectory } from '@queries/channel/directory';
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
    /** The drafts the card created, as the agent receives them. */
    createdDrafts: CreateCalendarEvent[];
  }
}
window.calendarFixture = { refreshCalendar: handleRefreshCalendar };
window.createdDrafts = [];
initializeLexical();
document.documentElement.dataset.touchDevice = String(isTouchDevice());
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

const params = new URLSearchParams(location.search);

/**
 * An agent's drafted event, noon to one New York time on Wednesday 2 January
 * 2030, in the real draft composer and its preview over the real calendar and
 * inbox queries. `?calendar=<id>` is the calendar the agent asked for;
 * `?weekly` makes it repeat on Wednesdays.
 */
const DRAFT = {
  title: 'Customer demo',
  calendarId: params.get('calendar') ?? undefined,
  recurrenceLines: params.has('weekly') ? ['RRULE:FREQ=WEEKLY;BYDAY=WE'] : [],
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
          sink={{
            canAct: () => true,
            lockedNotice: () => undefined,
            onExecute: async (created) => {
              window.createdDrafts.push(created);
              return true;
            },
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
      <AnalyticsContextProvider>
        <QueryClientProvider client={queryClient}>
          {/* The description's mention menu reads the app's channel directory. */}
          <ChannelDirectoryProvider
            directory={staticChannelDirectory(() => [])}
          >
            <Fixture />
          </ChannelDirectoryProvider>
        </QueryClientProvider>
      </AnalyticsContextProvider>
    ),
    root
  );
