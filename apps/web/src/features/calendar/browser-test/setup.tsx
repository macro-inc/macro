import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarGridBanners } from '../../calendar-view/components/CalendarGridBanners';
import { AgendaBanners } from '../../calendar-view/views/agenda/AgendaSetup';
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

/**
 * A phone's calendar page: the banners and a stand-in for the grid or
 * Agenda's list, in the workspace's column, under a bottom bar that floats
 * over the column's end as the app's does.
 */
function PhonePage(props: { agenda: boolean }) {
  const content = () => (
    <div data-testid="calendar-content" class="min-h-0 flex-1" />
  );
  return (
    <div class="flex h-dvh flex-col bg-page text-ink">
      <Switch>
        <Match when={props.agenda}>
          {content()}
          <AgendaBanners data={undefined} />
        </Match>
        <Match when={!props.agenda}>
          <CalendarGridBanners syncing={false} data={undefined} />
          {content()}
        </Match>
      </Switch>
      <nav
        aria-label="Bottom bar"
        class="fixed inset-x-0 bottom-0 bg-surface"
        style={{ height: `${BOTTOM_BAR_HEIGHT}px` }}
      />
    </div>
  );
}

/**
 * The banners above the calendar grid over the real inbox and calendar
 * queries. `?syncing` shows the first sync running; `?phone=grid` or
 * `?phone=agenda` shows a phone's grid or Agenda page.
 */
function Fixture() {
  const phone = params.get('phone');
  return (
    <QueryClientProvider client={queryClient}>
      <Switch>
        <Match when={phone}>
          <PhonePage agenda={phone === 'agenda'} />
        </Match>
        <Match when={!phone}>
          <main class="w-[720px] bg-page py-2 text-ink">
            <CalendarGridBanners
              syncing={params.has('syncing')}
              data={undefined}
            />
          </main>
        </Match>
      </Switch>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
