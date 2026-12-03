import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarGrid } from '../../calendar/components/CalendarGrid';
import type { CalendarGridPeriodView } from '../../calendar/types';
import { MobileCalendarGridAxis } from '../views/mobile/calendar-grid-axis';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const PERIODS: Record<string, CalendarGridPeriodView> = {
  day: 'timeGridDay',
  '3days': 'timeGridThreeDay',
  week: 'timeGridWeek',
};
const VIEW =
  PERIODS[new URLSearchParams(location.search).get('view') ?? ''] ??
  'timeGridDay';

/**
 * The phone time grid of 2 January 2030 laid out as the calendar page lays it
 * out: one stationary hour gutter beside the page, mirroring the grid's hour
 * labels and current time. `?view=` picks day (the default), 3days or week.
 */
function Fixture() {
  const [viewport, setViewport] = createSignal<HTMLElement>();
  const [page, setPage] = createSignal<HTMLElement>();
  return (
    <main class="calendar-view-content flex h-dvh flex-col bg-page text-ink">
      <div
        ref={setViewport}
        class="relative flex min-h-0 flex-1 overflow-hidden"
      >
        <MobileCalendarGridAxis
          root={page}
          viewport={viewport}
          paused={() => false}
        />
        <div
          class="min-h-0 overflow-hidden"
          style={{
            width: 'calc(100% - var(--calendar-phone-axis-width))',
            'margin-left': 'var(--calendar-phone-axis-width)',
          }}
        >
          <div ref={setPage} class="phone-time-page relative size-full">
            <CalendarGrid
              initialDate={new Date(2030, 0, 2)}
              events={[]}
              eventsById={new Map()}
              settings={{
                initialView: VIEW,
                showWeekends: true,
                compactAllDaySlot: true,
                weekStartsOn: 0,
                timeFormat: '12-hour',
                useNarrowDayHeaders: true,
                useNarrowEventContent: false,
              }}
              selection={{ color: '#609fe2' }}
            />
          </div>
        </div>
      </div>
    </main>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
