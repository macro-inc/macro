import '@fontsource-variable/inter';
import '../../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { SnapPager } from '@ui/components/SnapPager/SnapPager';
import { createSignal, For, onCleanup, onMount } from 'solid-js';
import { render } from 'solid-js/web';
import {
  CalendarPageRenderer,
  type CalendarPageRenderHandle,
} from '../../components/CalendarPageRenderer';
import {
  type CalendarPageId,
  CalendarPagerContextProvider,
  useCalendarPager,
} from '../../components/CalendarPagerContext';
import { StagedCalendarPages } from '../../components/StagedCalendarPages';
import { useCalendarOccurrenceData } from '../../hooks/use-calendar-occurrence-data';
import type { ScheduleIdle } from '../../primitives/create-page-staging';
import type { CalendarEvent, CalendarGridPeriodView } from '../../types';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Light');

const params = new URLSearchParams(location.search);
const VIEWS: Record<string, CalendarGridPeriodView> = {
  day: 'timeGridDay',
  week: 'timeGridWeek',
  month: 'dayGridMonth',
};
const NO_EVENTS: CalendarEvent[] = [];
const NO_EVENTS_BY_ID = new Map<string, CalendarEvent>();

// `?idle=held` keeps the pages the pager builds off screen waiting until a
// test calls `pagerFixture.runIdle()`, as a busy main thread would.
const idleQueue: { work: () => void }[] = [];
const heldSchedule: ScheduleIdle = (work) => {
  const entry = { work };
  idleQueue.push(entry);
  return () => {
    const index = idleQueue.indexOf(entry);
    if (index >= 0) idleQueue.splice(index, 1);
  };
};

declare global {
  interface Window {
    pagerFixture: {
      /** Runs the oldest waiting idle work; false when none waits. */
      runIdle: () => boolean;
      /** The pager's phase: `idle` once a gesture has settled. */
      phase?: () => string;
    };
  }
}
window.pagerFixture = {
  runIdle: () => {
    const entry = idleQueue.shift();
    entry?.work();
    return entry !== undefined;
  },
};

/** One page as the calendar page draws it: a real grid on the page's date. */
function FixturePage(props: { id: CalendarPageId }) {
  const pager = useCalendarPager();
  const [grid, setGrid] = createSignal<CalendarPageRenderHandle>();
  const data = useCalendarOccurrenceData({ range: () => undefined });
  onMount(() =>
    onCleanup(
      pager.registerPage({
        id: props.id,
        api: () => grid()?.api(),
        dateInfo: () => grid()?.dateInfo(),
        element: () => grid()?.element(),
        data,
      })
    )
  );
  return (
    <div class="relative size-full min-w-0 min-h-0">
      <CalendarPageRenderer
        date={pager.pageDate(props.id)}
        dateInfo={pager.pageDateInfo(props.id)}
        interactive={pager.isActive(props.id)}
        initialScrollTop={pager.scrollTop()}
        events={NO_EVENTS}
        eventsById={NO_EVENTS_BY_ID}
        settings={{
          initialView: pager.periodView(),
          showWeekends: true,
          weekStartsOn: 0,
          timeFormat: '12-hour',
          useNarrowDayHeaders: false,
          useNarrowEventContent: false,
        }}
        selection={{ color: '#609fe2' }}
      >
        {(handle) => {
          setGrid(handle);
          onCleanup(() => setGrid(undefined));
          return null;
        }}
      </CalendarPageRenderer>
    </div>
  );
}

function Controls() {
  const pager = useCalendarPager();
  return (
    <div class="flex gap-2 p-2">
      <button type="button" onClick={pager.previousPeriod}>
        Previous
      </button>
      <button type="button" onClick={pager.navigateToToday}>
        Today
      </button>
      <button type="button" onClick={pager.nextPeriod}>
        Next
      </button>
      <For each={Object.entries(VIEWS)}>
        {([name, view]) => (
          <button
            type="button"
            aria-pressed={pager.periodView() === view}
            onClick={() => pager.changeView(view)}
          >
            {name}
          </button>
        )}
      </For>
    </div>
  );
}

/**
 * The calendar's pager (`CalendarPagerContextProvider` and the staged page
 * frames) over real grids with no events, opened on `?view=` (`day`, `week`
 * by default, `month`) of today's date.
 */
function Fixture() {
  const [view, setView] = createSignal<CalendarGridPeriodView>(
    VIEWS[params.get('view') ?? 'week'] ?? 'timeGridWeek'
  );
  return (
    <main class="flex h-dvh flex-col bg-page text-ink">
      <CalendarPagerContextProvider
        initialView={view()}
        showWeekends={() => true}
        weekStartsOn={() => 0}
        onNavigate={() => {}}
        onViewChange={setView}
      >
        <Controls />
        <Pages />
      </CalendarPagerContextProvider>
    </main>
  );
}

function Pages() {
  const pager = useCalendarPager();
  window.pagerFixture.phase = pager.pager.phase;
  return (
    <SnapPager.Root controller={pager.pager}>
      <div class="relative flex min-h-0 min-w-0 flex-1 overflow-hidden">
        <SnapPager.Viewport class="size-full min-w-0 min-h-0" data-pager>
          <StagedCalendarPages
            inert={(id) =>
              !pager.isActive(id) || pager.pager.phase() !== 'idle'
            }
            schedule={params.get('idle') === 'held' ? heldSchedule : undefined}
          >
            {(id) => <FixturePage id={id} />}
          </StagedCalendarPages>
        </SnapPager.Viewport>
      </div>
    </SnapPager.Root>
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
