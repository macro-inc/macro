import {
  createEffect,
  createMemo,
  createRenderEffect,
  createSignal,
  on,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import {
  CalendarGrid,
  type CalendarGridHandle,
  type CalendarGridLayout,
} from './CalendarGrid';
import type { CalendarPageBindings } from './CalendarPagerContext';

interface SharedCalendarGridProps {
  date: Date;
  position: number;
  trackOrigin: number;
  phase: 'idle' | 'scrolling';
  loading?: boolean;
  nativeScrolling: boolean;
  bindings: CalendarPageBindings;
  onHandle: (handle: CalendarGridHandle) => () => void;
  onReady?: () => void;
  onLayoutChange?: (layout: CalendarGridLayout) => void;
}

/** One interactive grid follows the active data owner inside the native snap rail. */
export function SharedCalendarGrid(props: SharedCalendarGridProps) {
  let surface: HTMLDivElement | undefined;
  const [handle, setHandle] = createSignal<CalendarGridHandle>();
  let previousPosition = props.position;
  const snapshot = createMemo(
    (previous?: { date: Date; bindings: CalendarPageBindings }) => {
      if (props.nativeScrolling && previous) return previous;
      const bindings = props.bindings;
      return {
        date: props.date,
        bindings: {
          initialScrollTop: bindings.initialScrollTop,
          events: bindings.events,
          eventsById: bindings.eventsById,
          settings: bindings.settings,
          selection: bindings.selection,
          emphasizedEventIds: bindings.emphasizedEventIds,
          dayDraft: bindings.dayDraft,
          eventTimeChangePending: bindings.eventTimeChangePending,
          onDatesSet: bindings.onDatesSet,
          onEventInteractionChange: bindings.onEventInteractionChange,
          onEventTimeChange: bindings.onEventTimeChange,
        },
      };
    }
  );

  function Capture(child: { handle: CalendarGridHandle }) {
    setHandle(child.handle);
    onCleanup(() => setHandle(undefined));
    onCleanup(props.onHandle(child.handle));
    return null;
  }

  // Planned dates, not callbacks from a recycled slot, drive the API.
  createRenderEffect(() => {
    const expected = snapshot().date.getTime();
    const view = snapshot().bindings.settings.initialView;
    const api = handle()?.api();
    if (!api || api.view.type !== view) return;
    if (api.getDate().getTime() !== expected) {
      untrack(() => api.gotoDate(new Date(expected)));
    }
    untrack(() => props.onReady?.());
  });

  const layoutView = createMemo(() => snapshot().bindings.settings.initialView);
  createEffect(
    on(
      [() => handle()?.element(), () => handle()?.api(), layoutView],
      ([element, api, view]) => {
        if (!element || !api) return;
        const header = element.querySelector<HTMLElement>('.fc-col-header');
        const axis = element.querySelector<HTMLElement>('.fc-timegrid-axis');
        if (!header) return;
        const measure = () => {
          const bounds = header.getBoundingClientRect();
          if (bounds.width <= 0) return;
          props.onLayoutChange?.({
            view,
            axisWidth: axis?.getBoundingClientRect().width ?? 0,
            contentWidth: bounds.width,
            headerHeight: bounds.height,
          });
        };
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(header);
        if (axis) observer.observe(axis);
        onCleanup(() => observer.disconnect());
      }
    )
  );

  createEffect(() => {
    const position = props.position;
    const direction = Math.sign(position - previousPosition);
    previousPosition = position;
    if (!direction || props.nativeScrolling || !surface?.animate) return;
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    surface.getAnimations().forEach((animation) => animation.cancel());
    surface.animate(
      [
        { transform: `translateX(${direction * 2}%)`, opacity: 0.75 },
        { transform: 'translateX(0)', opacity: 1 },
      ],
      { duration: 140, easing: 'ease-out' }
    );
  });

  return (
    <div
      ref={surface}
      data-calendar-live-grid=""
      aria-busy={props.loading}
      class="absolute top-0 bottom-0 z-10 min-w-0"
      style={{
        width: 'calc(100% / 2001)',
        left: `calc(${1000 + props.position - props.trackOrigin} * 100% / 2001)`,
        visibility: props.phase === 'idle' ? 'visible' : 'hidden',
        'pointer-events':
          props.phase === 'idle' && !props.loading ? undefined : 'none',
      }}
    >
      <div
        class="size-full"
        classList={{
          'phone-time-page': snapshot().bindings.settings.compactAllDaySlot,
        }}
      >
        <Show keyed when={snapshot().bindings.settings.initialView}>
          {(view) => (
            <CalendarGrid
              {...snapshot().bindings}
              settings={{ ...snapshot().bindings.settings, initialView: view }}
              initialDate={untrack(() => snapshot().date)}
            >
              {(grid) => <Capture handle={grid} />}
            </CalendarGrid>
          )}
        </Show>
      </div>
    </div>
  );
}
