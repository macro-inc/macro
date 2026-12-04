import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { calendarKeys } from '@queries/calendar/keys';
import { handleRefreshCalendar } from '@queries/calendar/sync';
import { calendarTeamKeys } from '@queries/calendar/team-keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { TeamOooUpcomingList } from '../../calendar-view/components/CalendarSidebar';

declare global {
  interface Window {
    calendarFixture: {
      /** Hands the app a `refresh_calendar` frame, as its socket does. */
      refreshCalendar: (payload: unknown) => void;
    };
    teamCacheFixture: {
      /**
       * How long ago the oldest answer of a team calendar query landed, or
       * undefined while none holds an answer.
       */
      oldestAnswerAge: () => number | undefined;
    };
  }
}
window.calendarFixture = { refreshCalendar: handleRefreshCalendar };
window.teamCacheFixture = {
  oldestAnswerAge: () => {
    const [scope, name] = calendarKeys.teamOutOfOffice._def;
    const answeredAt = queryClient
      .getQueryCache()
      .findAll({
        predicate: ({ queryKey: key }) =>
          key[0] === calendarTeamKeys._def[0] ||
          (key[0] === scope && key[1] === name),
      })
      .filter((query) => query.state.data !== undefined)
      .map((query) => query.state.dataUpdatedAt);
    return answeredAt.length > 0
      ? Date.now() - Math.min(...answeredAt)
      : undefined;
  },
};
document.documentElement.dataset.touchDevice = String(isTouchDevice());

/** The calendar sidebar's team out-of-office list over the real queries. */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <main class="w-72 bg-page p-4 text-ink">
        <h1 class="pb-2 text-sm font-medium">Team out of office</h1>
        <TeamOooUpcomingList />
      </main>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
