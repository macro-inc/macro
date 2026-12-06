import '@fontsource-variable/inter';
import '../../../../index.css';
import {
  type CalendarNavigationContext,
  CalendarNavigationProvider,
} from '@app/features/calendar/context/calendar-navigation-context';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import type { CalendarEventEntity, WithSearch } from '@entity';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { addDays, addMonths, addWeeks } from 'date-fns';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../theme/themes/macro-light';
import { Header } from '../../components/Header';
import { CalendarHeaderSkeleton } from '../../views/CalendarMainSkeleton';
import { HEADER_FIXTURE } from './fixture-state';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';

// `?width=` is the calendar pane's width, `?month=2026-09` the month shown,
// `?view=` the period, `?sidebar=closed` adds Show navigation, and
// `?search=off` drops the search lane; `window.calendarHeader` changes them
// in place. The loading skeleton is drawn below the header at the same width.
const params = new URLSearchParams(location.search);
const monthDate = (month: string) => new Date(`${month}-15T12:00:00`);

const [width, setWidth] = createSignal(Number(params.get('width') ?? 1120));
const [date, setDate] = createSignal(
  monthDate(params.get('month') ?? '2026-09')
);
const { view, setView } = HEADER_FIXTURE;
// Search's people filters read the viewer's teammates; nothing answers them.
const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});
const step = (from: Date, direction: 1 | -1) => {
  const period = view();
  if (period === 'dayGridMonth') return addMonths(from, direction);
  if (period === 'timeGridDay') return addDays(from, direction);
  return addWeeks(from, direction);
};
const navigation: CalendarNavigationContext = {
  periodView: view,
  activeDate: date,
  navigationDate: date,
  displayRange: () => undefined,
  weekRange: () => undefined,
  visibleRange: () => undefined,
  gotoDate: setDate,
  navigateToDate: setDate,
  navigateToToday: () => setDate(new Date()),
  previousPeriod: () => setDate(step(date(), -1)),
  nextPeriod: () => setDate(step(date(), 1)),
  changeView: setView,
};

declare global {
  interface Window {
    calendarHeader: {
      setWidth: (width: number) => void;
      setMonth: (month: string) => void;
      setView: (view: CalendarPeriodView) => void;
      setSidebarClosed: (closed: boolean) => void;
      setSearchEnabled: (enabled: boolean) => void;
      setSearchResults: (results: FixtureSearchResult[]) => void;
    };
  }
}

/** A calendar search row: its title, and the people a word found it by. */
type FixtureSearchResult = { name: string; people?: string[] };

const searchResult = (
  result: FixtureSearchResult,
  index: number
): WithSearch<CalendarEventEntity> => ({
  type: 'calendar_event',
  id: `00000000-0000-4000-8000-${String(index + 1).padStart(12, '0')}`,
  name: result.name,
  ownerId: 'macro|viewer@example.com',
  status: 'confirmed',
  time: {
    kind: 'timed',
    startsAt: '2026-09-15T14:00:00Z',
    endsAt: '2026-09-15T15:00:00Z',
  },
  isReadOnly: false,
  search: {
    nameHighlight: null,
    senderHighlightTerms: null,
    contentHitData: result.people?.map((content) => ({ content })) ?? null,
    source: 'service',
  },
});
window.calendarHeader = {
  setWidth,
  setMonth: (month) => setDate(monthDate(month)),
  setView,
  setSidebarClosed: HEADER_FIXTURE.setSidebarClosed,
  setSearchEnabled: HEADER_FIXTURE.setSearchEnabled,
  setSearchResults: (results) =>
    HEADER_FIXTURE.setSearchResults(results.map(searchResult)),
};

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <div class="flex min-h-screen flex-col gap-6 bg-page p-4">
        <div
          data-view-shell-main=""
          data-fixture-pane="header"
          class="flex flex-col rounded-xl bg-surface"
          style={{ width: `${width()}px` }}
        >
          <QueryClientProvider client={queryClient}>
            <CalendarNavigationProvider value={navigation}>
              <Header presentation="workspace" />
            </CalendarNavigationProvider>
          </QueryClientProvider>
          <div data-fixture-grid class="h-24 border-edge-muted border-t" />
        </div>
        <div
          data-fixture-pane="skeleton"
          class="flex flex-col rounded-xl bg-surface"
          style={{ width: `${width()}px` }}
        >
          <CalendarHeaderSkeleton date={date()} period={view()} />
        </div>
      </div>
    ),
    root
  );
