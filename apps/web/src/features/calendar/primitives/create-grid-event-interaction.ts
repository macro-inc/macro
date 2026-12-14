import { createSolidMachine } from '@macro-inc/machine/solid';
import { type Accessor, createMemo } from 'solid-js';
import type { DayDraftRangeBinding } from '../core/day-draft';

const LOST_GESTURE_TIMEOUT_MS = 60_000;

type Press = { t: 'pressed'; mouse: boolean };
type Drag = { t: 'dragging'; el: HTMLElement; draft?: DayDraftRangeBinding };
type Held = Press | (Drag & { mouse: boolean });
type Gesture = { t: 'idle' } | Held;

type GestureEvent = Press | Drag | { t: 'finish' };

function watchRelease(state: Held, dispatch: (event: GestureEvent) => void) {
  const controller = new AbortController();
  const options = { capture: true, signal: controller.signal };
  const finish = () => dispatch({ t: 'finish' });
  const cancel = () => {
    finish();
    // A lost mouseup leaves FullCalendar dragging and swallows the next
    // resize. Its mouse listener is on document. Touch still ends on the
    // original target, even when pointercancel handed a swipe to the pager.
    if (state.mouse) document.dispatchEvent(new MouseEvent('mouseup'));
  };
  let timeout = setTimeout(cancel, LOST_GESTURE_TIMEOUT_MS);
  const keepAlive = (event: PointerEvent) => {
    if (!event.buttons) return;
    clearTimeout(timeout);
    timeout = setTimeout(cancel, LOST_GESTURE_TIMEOUT_MS);
  };
  window.addEventListener('pointermove', keepAlive, options);

  // A click has no FullCalendar stop callback. Once a drag starts, its
  // asynchronous stop callback owns normal release, even outside the grid.
  if (state.t === 'pressed') {
    window.addEventListener(
      state.mouse ? 'mouseup' : 'touchend',
      finish,
      options
    );
  }
  window.addEventListener('touchcancel', finish, options);
  window.addEventListener('pointercancel', cancel, options);
  window.addEventListener('blur', cancel, { signal: controller.signal });
  window.addEventListener(
    'keydown',
    (event) => {
      if (event.key === 'Escape') cancel();
    },
    options
  );
  return () => {
    clearTimeout(timeout);
    controller.abort();
  };
}

/** FullCalendar remembers the pressed instance before it announces a drag. */
export function createGridEventInteraction(
  onChange: (active: boolean) => void
) {
  const machine = createSolidMachine<Gesture, GestureEvent>({
    initial: { t: 'idle' },
    def: {
      idle: {
        on: (_, event) => {
          if (event.t === 'pressed') return { state: event };
        },
      },
      pressed: {
        on: (state, event) => {
          if (event.t === 'finish') return { state: { t: 'idle' } };
          if (event.t === 'dragging')
            return { state: { ...event, mouse: state.mouse } };
        },
      },
      dragging: {
        on: (_, event) => {
          if (event.t === 'finish') return { state: { t: 'idle' } };
        },
      },
    },
    scopes: {
      pressed: watchRelease,
      dragging: (state, dispatch) => {
        const stop = watchRelease(state, dispatch);
        onChange(true);
        state.draft?.startInteraction();
        return () => {
          stop();
          state.draft?.stopInteraction();
          onChange(false);
        };
      },
    },
  });

  return {
    press(event: MouseEvent | TouchEvent) {
      if (event instanceof MouseEvent && event.button !== 0) return;
      if (
        event.target instanceof Element &&
        event.target.closest('.fc-event-draggable, .fc-event-resizer')
      ) {
        machine.dispatch({
          t: 'pressed',
          mouse: event instanceof MouseEvent,
        });
      }
    },
    start(el: HTMLElement, draft?: DayDraftRangeBinding) {
      machine.dispatch({ t: 'dragging', el, draft });
    },
    stop({ el }: { el: HTMLElement }) {
      const active = machine.matches('dragging');
      if (active?.el !== el) return;
      // Stop fires just before drop/resize, in the same call stack.
      queueMicrotask(() => {
        if (machine.state() === active) machine.dispatch({ t: 'finish' });
      });
    },
    dragging: () => machine.matches('dragging'),
    hold<T>(source: Accessor<T>) {
      return createMemo<T>(
        (last) => (machine.matches('idle') ? source() : last),
        source()
      );
    },
  };
}
