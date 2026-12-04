import '@fontsource-variable/inter';
import '../../../../index.css';
import { ItemDndProvider } from '@app/components/app/ItemDragAndDrop';
import {
  type CalendarNavigationContext,
  CalendarNavigationProvider,
} from '@app/features/calendar/context/calendar-navigation-context';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../theme/themes/macro-light';
import { upcomingEventWhen } from '../../calendar-call-sidebar';
import { CalendarSidebar } from '../../components/CalendarSidebar';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';

const [date, setDate] = createSignal(new Date('2026-09-15T12:00:00'));
const navigation: CalendarNavigationContext = {
  periodView: () => 'timeGridWeek',
  activeDate: date,
  navigationDate: date,
  displayRange: () => undefined,
  weekRange: () => undefined,
  visibleRange: () => undefined,
  gotoDate: setDate,
  navigateToDate: setDate,
  navigateToToday: () => setDate(new Date()),
  previousPeriod: () => {},
  nextPeriod: () => {},
  changeView: () => {},
};
declare global {
  interface Window {
    calendarSidebar: { upcomingEventWhen: typeof upcomingEventWhen };
  }
}
// How an upcoming row words its start, for times no signed-out sidebar lists.
window.calendarSidebar = { upcomingEventWhen };

// No one is signed in, so the sidebar's lists read nothing.
const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});

/** The real desktop calendar sidebar, in a 260px aside, inside the app's drag provider. */
function Fixture() {
  return (
    <ItemDndProvider>
      <div class="flex h-screen bg-page">
        <div data-fixture-pane="sidebar" class="flex w-[260px] flex-col">
          <CalendarNavigationProvider value={navigation}>
            <CalendarSidebar />
          </CalendarNavigationProvider>
        </div>
      </div>
    </ItemDndProvider>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <MobileSettingsProvider>
          <MemoryRouter>
            <Route path="*" component={Fixture} />
          </MemoryRouter>
        </MobileSettingsProvider>
      </QueryClientProvider>
    ),
    root
  );
