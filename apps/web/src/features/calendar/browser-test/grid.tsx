import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  type CalendarOccurrenceQueryRange,
  createCalendarOccurrenceQueryRange,
} from '@queries/calendar/occurrences';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarEmbed } from '../components/CalendarEmbed';
import { CalendarGrid } from '../components/CalendarGrid';
import { useCalendarOccurrenceData } from '../hooks/use-calendar-occurrence-data';
import type { CalendarGridPeriodView } from '../types';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const params = new URLSearchParams(location.search);
const VIEWS: Record<string, CalendarGridPeriodView> = {
  month: 'dayGridMonth',
  week: 'timeGridWeek',
  day: 'timeGridDay',
  threeDay: 'timeGridThreeDay',
};
const VIEW: CalendarGridPeriodView =
  VIEWS[params.get('view') ?? 'week'] ?? 'timeGridWeek';
const WEEK_STARTS_ON = params.get('weekStartsOn') === '1' ? 1 : 0;
const PAGE = params.get('surface') === 'page';

/**
 * The calendar's grid over the calendar's own occurrence data: the range the
 * grid shows is the range read, as on the calendar page. `?view=` (`month`,
 * `week`, `day`, `threeDay`; the week by default) picks the view of 2 January
 * 2030, and `?weekStartsOn=1` starts weeks on Monday. `?surface=page` draws the
 * grid as the calendar page does, outside an embed.
 */
function Fixture() {
  const [range, setRange] = createSignal<CalendarOccurrenceQueryRange>();
  const data = useCalendarOccurrenceData({ range });
  const settings = {
    initialView: VIEW,
    showDayHeaders: true,
    showWeekends: true,
    weekStartsOn: WEEK_STARTS_ON,
    timeFormat: '12-hour',
  } as const;
  const onDatesSet = (info: { start: Date; end: Date }) =>
    setRange(createCalendarOccurrenceQueryRange(info.start, info.end));
  return (
    <main class="h-dvh bg-page p-4 text-ink">
      <Show
        when={PAGE}
        fallback={
          <CalendarEmbed
            initialDate={new Date(2030, 0, 2)}
            events={data.visibleEvents()}
            eventsById={data.eventsById()}
            settings={settings}
            selection={{ color: '#609fe2' }}
            onDatesSet={onDatesSet}
          />
        }
      >
        <CalendarGrid
          initialDate={new Date(2030, 0, 2)}
          events={data.visibleEvents()}
          eventsById={data.eventsById()}
          settings={{
            ...settings,
            showAllDaySlot: true,
            useNarrowDayHeaders: false,
            useNarrowEventContent: false,
          }}
          selection={{ color: '#609fe2' }}
          onDatesSet={onDatesSet}
        />
      </Show>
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
