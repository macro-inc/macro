import type { Calendar } from '@fullcalendar/core';
import { Telemetry } from '@macro-inc/observability';
import {
  type Accessor,
  createRenderEffect,
  createSignal,
  type JSX,
  onCleanup,
  Show,
  splitProps,
  untrack,
} from 'solid-js';
import type { CalendarPageDateInfo } from '../core/page-range';
import { timeGridScroller } from '../utils/time-grid-scroller';
import {
  CalendarGrid,
  type CalendarGridHandle,
  type CalendarGridProps,
} from './CalendarGrid';

export interface CalendarPageRenderHandle
  extends Omit<CalendarGridHandle, 'dateInfo'> {
  dateInfo: Accessor<CalendarPageDateInfo>;
}

interface CalendarPageRendererProps
  extends Omit<CalendarGridProps, 'initialDate' | 'children'> {
  date: Date;
  dateInfo: CalendarPageDateInfo;
  interactive: boolean;
  children?: (handle: CalendarPageRenderHandle) => JSX.Element;
}

/** Each recycled slot owns one real grid; only changing view type replaces it. */
export function CalendarPageRenderer(props: CalendarPageRendererProps) {
  const [local, gridProps] = splitProps(props, [
    'date',
    'dateInfo',
    'interactive',
    'children',
  ]);
  const [full, setFull] = createSignal<CalendarGridHandle>();
  let initialized: Calendar | undefined;
  const emptyElements = new Map<string, HTMLElement>();
  const handle: CalendarPageRenderHandle = {
    element: () => full()?.element(),
    api: () => full()?.api(),
    dateInfo: () => local.dateInfo,
    get eventElements() {
      return full()?.eventElements ?? emptyElements;
    },
    chipMounts: () => {
      full()?.chipMounts();
      return undefined;
    },
  };

  function Capture(child: { grid: CalendarGridHandle }) {
    setFull(child.grid);
    onCleanup(() => setFull(undefined));
    return null;
  }

  createRenderEffect(() => {
    const expected = local.date.getTime();
    const view = gridProps.settings.initialView;
    const api = full()?.api();
    const element = full()?.element();
    if (!api || api.view.type !== view) return;
    const changed = api.getDate().getTime() !== expected;
    const scrollTop = untrack(
      () => gridProps.initialScrollTop ?? timeGridScroller(element)?.scrollTop
    );
    // FullCalendar callbacks can write Solid state; do not subscribe to those writes.
    untrack(() => {
      if (changed) {
        const span = Telemetry.span('calendar.page.retarget', {
          sampling: 'perf',
        });
        try {
          span.run(() => api.gotoDate(new Date(expected)));
        } finally {
          span.end();
        }
      }
      const scroller = timeGridScroller(element);
      if (scroller && (changed || initialized !== api)) {
        if (scrollTop !== undefined) scroller.scrollTop = scrollTop;
        initialized = api;
      }
    });
  });

  return (
    <div
      class="relative size-full min-h-0 min-w-0"
      data-calendar-renderer="grid"
      inert={!local.interactive}
    >
      <Show keyed when={gridProps.settings.initialView}>
        {(view) => (
          <CalendarGrid
            {...gridProps}
            settings={{ ...gridProps.settings, initialView: view }}
            initialDate={untrack(() => local.date)}
          >
            {(grid) => <Capture grid={grid} />}
          </CalendarGrid>
        )}
      </Show>
      {local.children?.(handle)}
    </div>
  );
}
