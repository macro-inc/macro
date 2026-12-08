import { PopupPositioner } from '@core/component/GeneralizedPopup/PopupPositioner';
import { toast } from '@core/component/Toast/Toast';
import { isMobile } from '@core/mobile/isMobile';
import { cn } from '@ui';
import { createEffect, createSignal, onCleanup, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import {
  type CalendarEventTimeLock,
  calendarEventTimeLockMessage,
  LOCKED_DRAG_THRESHOLD_PX,
  lockedDragOffset,
} from '../utils/event-interaction';

/** How long the reason stays beside the event after the pointer lets go. */
const HINT_LINGER_MS = 1500;
/** The reason's fade, and the event's spring back to its slot (`calendar.css`). */
const SETTLE_MS = 150;
/**
 * How long the status line stays empty before a reason, so a reason repeated
 * right after the last is read out again.
 */
const ANNOUNCE_GAP_MS = 100;
/** How far a finger moves before a long press becomes a scroll. */
const TOUCH_SLOP_PX = 10;
/** Long enough after a release for its click to arrive. */
const CLICK_WINDOW_MS = 400;

function pull(chip: HTMLElement, x: number, y: number) {
  const offset = lockedDragOffset(x, y);
  chip.style.setProperty('--calendar-locked-drag-x', `${offset.x}px`);
  chip.style.setProperty('--calendar-locked-drag-y', `${offset.y}px`);
}

/** Lets the event go back to its slot: a spring, or a snap with reduced motion. */
function settle(chip: HTMLElement) {
  chip.dataset.lockedDrag = 'settling';
  setTimeout(() => {
    if (chip.dataset.lockedDrag !== 'settling') return;
    delete chip.dataset.lockedDrag;
    chip.style.removeProperty('--calendar-locked-drag-x');
    chip.style.removeProperty('--calendar-locked-drag-y');
  }, SETTLE_MS);
}

/**
 * Keeps the click a release ends with from opening the event. A release that
 * makes no click (outside the window, or a finger) leaves it armed only until
 * the next press, so a later click still lands.
 */
function swallowNextClick() {
  const swallow = (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
    stop();
  };
  const stop = () => {
    clearTimeout(timer);
    window.removeEventListener('click', swallow, true);
    window.removeEventListener('pointerdown', stop, true);
  };
  const timer = setTimeout(stop, CLICK_WINDOW_MS);
  window.addEventListener('click', swallow, true);
  window.addEventListener('pointerdown', stop, true);
}

/**
 * Answers an attempt to drag or resize an event whose time can't change from
 * the calendar: the event follows the pointer a few pixels against growing
 * resistance, dimmed, then springs back, and nothing is saved. A phone shows
 * the reason in a toast; everything else shows it beside the event. A finger
 * lifts the event after the grid's long press; a mouse or pen after a few
 * pixels. A press that doesn't move is left alone, so the event opens.
 */
export function LockedEventDragFeedback(props: {
  host: HTMLElement | undefined;
  /** Why a chip's event won't move, or nothing for one that moves or isn't an event. */
  lockOf: (chip: HTMLElement) => CalendarEventTimeLock | undefined;
  /** The grid's long press before an event lifts under a finger. */
  longPressDelay: () => number | undefined;
}) {
  const [hint, setHint] = createSignal<{
    anchor: HTMLElement;
    lock: CalendarEventTimeLock;
  }>();
  const [fading, setFading] = createSignal(false);
  const [announcement, setAnnouncement] = createSignal('');
  let lingerTimer: ReturnType<typeof setTimeout> | undefined;
  let fadeTimer: ReturnType<typeof setTimeout> | undefined;
  let announceTimer: ReturnType<typeof setTimeout> | undefined;
  let endAttempt: (() => void) | undefined;

  const clearHintTimers = () => {
    clearTimeout(lingerTimer);
    clearTimeout(fadeTimer);
    clearTimeout(announceTimer);
  };
  const showHint = (anchor: HTMLElement, lock: CalendarEventTimeLock) => {
    clearHintTimers();
    setFading(false);
    setHint({ anchor, lock });
    // A live region only speaks on a change it sees, so the same reason again
    // is cleared first, for long enough that the change is noticed.
    setAnnouncement('');
    announceTimer = setTimeout(
      () => setAnnouncement(calendarEventTimeLockMessage(lock)),
      ANNOUNCE_GAP_MS
    );
  };
  const hideHint = () => {
    clearHintTimers();
    setHint(undefined);
    setAnnouncement('');
  };
  const releaseHint = () => {
    clearHintTimers();
    lingerTimer = setTimeout(() => {
      setFading(true);
      fadeTimer = setTimeout(hideHint, SETTLE_MS);
    }, HINT_LINGER_MS);
  };

  /** Follows one pointer from its press on `chip` until it lets go. */
  const follow = (
    press: PointerEvent,
    chip: HTMLElement,
    lock: CalendarEventTimeLock
  ) => {
    // A finger has to hold first, as it does to move an event, so a swipe
    // over the event still scrolls the grid.
    const touch = press.pointerType === 'touch';
    // The check the calendar picks its phone layout by: a phone says why in
    // a toast, everything else (touch screens included) beside the event.
    const phone = isMobile();
    let pulled = false;
    let longPress: ReturnType<typeof setTimeout> | undefined;

    const lift = () => {
      pulled = true;
      chip.dataset.lockedDrag = 'pulled';
      // Read when drawn, so the text follows the interface language.
      if (phone)
        toast.custom({
          get title() {
            return calendarEventTimeLockMessage(lock);
          },
        });
      else showHint(chip, lock);
    };
    const offset = (event: PointerEvent) => ({
      x: event.clientX - press.clientX,
      y: event.clientY - press.clientY,
    });
    const onMove = (event: PointerEvent) => {
      if (event.pointerId !== press.pointerId) return;
      const { x, y } = offset(event);
      if (!pulled) {
        const distance = Math.hypot(x, y);
        if (touch) {
          if (distance > TOUCH_SLOP_PX) end(false);
          return;
        }
        if (distance <= LOCKED_DRAG_THRESHOLD_PX) return;
        lift();
      }
      pull(chip, x, y);
    };
    const onUp = (event: PointerEvent) => {
      if (event.pointerId === press.pointerId) end(true);
    };
    const onCancel = (event: PointerEvent) => {
      if (event.pointerId === press.pointerId) end(false);
    };
    // A lifted event holds the finger: the page doesn't scroll under it.
    const onTouchMove = (event: TouchEvent) => {
      if (pulled) event.preventDefault();
    };
    const preventDefault = (event: Event) => event.preventDefault();
    const onSelectStart = (event: Event) => {
      if (pulled) event.preventDefault();
    };

    const listeners = [
      ['pointermove', onMove],
      ['pointerup', onUp],
      ['pointercancel', onCancel],
      ['selectstart', onSelectStart],
      ['dragstart', onSelectStart],
    ] as const;
    for (const [type, listener] of listeners)
      window.addEventListener(type, listener as EventListener, true);
    window.addEventListener('touchmove', onTouchMove, {
      capture: true,
      passive: false,
    });
    if (touch) {
      chip.addEventListener('contextmenu', preventDefault);
      longPress = setTimeout(lift, props.longPressDelay() ?? 0);
    }

    const end = (released: boolean) => {
      clearTimeout(longPress);
      for (const [type, listener] of listeners)
        window.removeEventListener(type, listener as EventListener, true);
      window.removeEventListener('touchmove', onTouchMove, true);
      // The context menu a long press brings up can follow the release.
      if (touch)
        setTimeout(
          () => chip.removeEventListener('contextmenu', preventDefault),
          CLICK_WINDOW_MS
        );
      endAttempt = undefined;
      if (!pulled) return;
      if (released) swallowNextClick();
      settle(chip);
      if (!phone) releaseHint();
    };
    endAttempt = () => end(false);
  };

  createEffect(() => {
    const host = props.host;
    if (!host) return;
    const onPointerDown = (event: PointerEvent) => {
      if (event.button !== 0 || !event.isPrimary || endAttempt) return;
      const chip = (event.target as Element | null)?.closest<HTMLElement>(
        '.fc-event'
      );
      if (!chip || !host.contains(chip)) return;
      const lock = props.lockOf(chip);
      if (lock) follow(event, chip, lock);
    };
    host.addEventListener('pointerdown', onPointerDown);
    onCleanup(() => host.removeEventListener('pointerdown', onPointerDown));
  });
  onCleanup(() => {
    endAttempt?.();
    clearHintTimers();
  });

  return (
    <>
      <span role="status" aria-live="polite" class="sr-only">
        {announcement()}
      </span>
      {/* Positioned without a dismissable layer: the reason takes no
          presses and never keeps another popover from closing. */}
      <Show when={hint()}>
        {(current) => (
          <Portal>
            <PopupPositioner
              anchor={current().anchor}
              placement="right-start"
              offset={8}
              class="z-modal pointer-events-none"
            >
              <div
                aria-hidden="true"
                class={cn(
                  'menu-surface max-w-60 px-3 py-2 text-sm text-ink-muted line-clamp-2',
                  'transition-opacity duration-150 motion-reduce:transition-none',
                  fading() && 'opacity-0'
                )}
              >
                {calendarEventTimeLockMessage(current().lock)}
              </div>
            </PopupPositioner>
          </Portal>
        )}
      </Show>
    </>
  );
}
