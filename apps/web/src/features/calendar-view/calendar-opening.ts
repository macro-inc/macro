import { perfMark } from '@app/observability/perf-marks';
import { calendarKeys } from '@queries/calendar/keys';
import {
  matchQuery,
  type Query,
  type QueryClient,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createContext,
  createSignal,
  onCleanup,
  onMount,
  useContext,
} from 'solid-js';

type Stage = 'placeholder' | 'shell' | 'page' | 'grid';
export const Opening = createContext<Accessor<Stage>>((): Stage => 'grid');

export function useCalendarOpening() {
  return useContext(Opening);
}

// Observe the actual fetch, including a link's target or an Agenda window.
// A render can reuse fresh data without starting a read at all.
function trackFirstRead(client: QueryClient) {
  const cache = client.getQueryCache();
  let first: Query | undefined;
  const stop = cache.subscribe((event) => {
    if (event.type !== 'updated') return;
    if (!first) {
      if (event.action.type !== 'fetch') return;
      if (!matchQuery({ queryKey: calendarKeys.occurrences._def }, event.query))
        return;
      first = event.query;
      perfMark('calendar.occurrences-started');
    } else if (
      event.query === first &&
      event.query.state.fetchStatus === 'idle'
    ) {
      stop();
      if (event.action.type === 'success')
        perfMark('calendar.occurrences-answered');
    }
  });
  onCleanup(stop);
  // A fresh cache hit should not attribute a later swipe or preload to startup.
  return () => {
    if (!first) stop();
  };
}

/** Only the native mobile route supplies a client for launch diagnostics. */
export function createCalendarOpening(nativeClient?: QueryClient) {
  const [stage, setStage] = createSignal<Stage>('placeholder');
  if (nativeClient) perfMark('calendar.view-loaded');
  const finishOpening = nativeClient && trackFirstRead(nativeClient);

  // A frame callback still runs before paint. Put each build in a separate
  // task after that frame, and cancel the outstanding work on navigation.
  let disposed = false;
  let frame: number;
  let timer: ReturnType<typeof setTimeout>;
  function afterPaint(build: () => void) {
    if (disposed) return;
    frame = requestAnimationFrame(() => {
      timer = setTimeout(build, 0);
    });
  }
  onCleanup(() => {
    disposed = true;
    cancelAnimationFrame(frame);
    clearTimeout(timer);
  });
  function mountGrid() {
    finishOpening?.();
    setStage('grid');
    if (nativeClient && !disposed) perfMark('calendar.mounted');
  }
  function mountPage() {
    if (nativeClient) perfMark('calendar.pages-staged');
    setStage('page');
    afterPaint(mountGrid);
  }
  function mountShell() {
    if (nativeClient) perfMark('calendar.skeleton-painted');
    setStage('shell');
    afterPaint(mountPage);
  }
  onMount(() => afterPaint(mountShell));

  return stage;
}
