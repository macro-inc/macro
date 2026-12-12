import { focusAfterTrigger } from '@core/component/hover-card-keyboard';
import { tabbable } from 'tabbable';
import type { ComposerReturnFocus } from '../core/composer-session';

/**
 * Keeps a portaled surface (a details card, the composer) in the page's Tab
 * order around `anchor`, what opened it: Shift+Tab from its start goes back
 * to `anchor`, and Tab past its end goes on to what follows `anchor`. Dialogs
 * and popups opened inside the surface keep their own Tab order.
 */
export function leaveSurfaceByTab(
  event: KeyboardEvent,
  surface: HTMLElement,
  anchor: () => HTMLElement | undefined
) {
  if (event.key !== 'Tab' || event.defaultPrevented) return;
  const controls = tabbable(surface).filter(
    (control) =>
      control.closest('[role="dialog"], [data-popper-positioner]') === surface
  );
  const atEdge = event.shiftKey
    ? event.target === surface || event.target === controls[0]
    : event.target === (controls.at(-1) ?? surface);
  if (!atEdge) return;
  const target = anchor();
  if (!target) return;
  if (event.shiftKey || !focusAfterTrigger(target, surface))
    target.focus({ preventScroll: true });
  if (!surface.contains(document.activeElement)) event.preventDefault();
}

/** Focuses the control after `from` in its composer form, where Tab would go. */
export function focusNextComposerControl(from: HTMLElement): boolean {
  const form = from.closest('form');
  if (!form) return false;
  const controls = tabbable(form);
  const index = controls.indexOf(from);
  const next = index < 0 ? undefined : controls[index + 1];
  if (!next) return false;
  next.focus();
  return true;
}

/** Focuses the first control inside `region`. */
export function focusFirstControl(region: HTMLElement) {
  tabbable(region)[0]?.focus();
}

/**
 * Whether a DOM activation event came from the keyboard (Enter/Space on a
 * FullCalendar chip emits a `KeyboardEvent`, while on a native `<button>` it
 * emits a `click` with `detail === 0` and empty `pointerType`).
 */
export function isKeyboardActivation(event: Event): boolean {
  if (event.type === 'keydown' || event.type === 'keyup') return true;
  if (
    'pointerType' in event &&
    typeof event.pointerType === 'string' &&
    event.pointerType !== ''
  ) {
    return false;
  }
  if ('detail' in event && typeof event.detail === 'number') {
    return event.detail === 0;
  }
  return false;
}

function isFocusableTarget(element: HTMLElement | undefined): boolean {
  return Boolean(
    element?.isConnected &&
      element !== document.body &&
      element !== document.documentElement &&
      !element.matches(':disabled') &&
      !element.closest('[inert]')
  );
}

/**
 * Resolves the element that should receive focus when the composer closes,
 * falling back to `fallback` when the opener unmounted, became disabled, or
 * sits inside an inert page.
 */
export function resolveComposerReturnFocus(
  target: ComposerReturnFocus | undefined,
  fallback: HTMLElement | undefined
): HTMLElement | undefined {
  const resolved = typeof target === 'function' ? target() : target;
  if (isFocusableTarget(resolved)) return resolved;
  return isFocusableTarget(fallback) ? fallback : undefined;
}

function findChip(
  root: ParentNode,
  matches: (renderId: string) => boolean
): HTMLElement | undefined {
  for (const chip of root.querySelectorAll<HTMLElement>(
    '[data-calendar-event-id]'
  )) {
    const id = chip.dataset.calendarEventId;
    if (id !== undefined && matches(id) && !chip.closest('[inert]')) {
      return chip;
    }
  }
  for (const row of root.querySelectorAll<HTMLElement>(
    '[data-agenda-occurrence]'
  )) {
    const id = row.dataset.agendaOccurrence;
    if (id !== undefined && matches(id) && !row.closest('[inert]')) {
      return row.querySelector<HTMLElement>('button') ?? undefined;
    }
  }
  return undefined;
}

/**
 * Finds the active rendered chip or agenda row for `eventId` inside `root`,
 * skipping chips on inert background pages.
 */
export function findCalendarEventChip(
  root: ParentNode | undefined,
  eventId: string
): HTMLElement | undefined {
  if (!root) return undefined;
  return findChip(root, (id) => id === eventId);
}

const occurrencePrefix = (eventId: string) =>
  `${JSON.stringify([eventId]).slice(0, -1)},`;

/**
 * Finds the first rendered chip or agenda row of any occurrence of the
 * canonical event `eventId`, whose occurrence ids are `[eventId, key]`.
 */
export function findCalendarEventOccurrenceChip(
  root: ParentNode,
  eventId: string
): HTMLElement | undefined {
  const prefix = occurrencePrefix(eventId);
  return findChip(root, (id) => id.startsWith(prefix));
}

const CLOSED_EDITOR_FOCUS_TIMEOUT_MS = 5_000;
// Closing dialogs and sheets restore focus as they finish animating out.
const FOCUS_SETTLE_MS = 1_000;

export interface ClosedEditorFocusTarget {
  /** The calendar the editor was opened from: the only place searched. */
  calendar: HTMLElement;
  /** The canonical id of the event to focus. */
  eventId: string;
  /** The occurrence to prefer, when the event has several on the page. */
  occurrenceKey?: string;
  /** The render id of the chip the editor was opened from, which may take
   * focus back as the editor closes and then leave the page. */
  openedFromId?: string;
}

/**
 * Once `editor` has left the page, focuses the target event's chip in its
 * calendar, waiting up to five seconds from the call for the calendar to draw
 * it. It acts only while focus rests where a closing editor leaves it (the
 * control that closed it, the page, the calendar, or the chip it was opened
 * from) and stops at the person's next key or pointer press, so it never
 * takes focus from wherever they have moved it.
 */
export function focusEventAfterEditorCloses(
  editor: HTMLElement,
  target: ClosedEditorFocusTarget
) {
  const { calendar, eventId, occurrenceKey, openedFromId } = target;
  const closedBy = document.activeElement;
  const resting = (active: Element | null) => {
    if (
      !(active instanceof HTMLElement) ||
      active === closedBy ||
      active === document.body ||
      active === calendar
    )
      return true;
    const holder = active.closest<HTMLElement>(
      '[data-calendar-event-id], [data-agenda-occurrence]'
    );
    const id =
      holder?.dataset.calendarEventId ?? holder?.dataset.agendaOccurrence;
    return openedFromId !== undefined && id === openedFromId;
  };
  const chip = () =>
    (occurrenceKey === undefined
      ? undefined
      : findCalendarEventChip(
          calendar,
          JSON.stringify([eventId, occurrenceKey])
        )) ?? findCalendarEventOccurrenceChip(calendar, eventId);

  let finished = false;
  let focused = false;
  let deadline: ReturnType<typeof setTimeout> | undefined;
  let next: ReturnType<typeof setTimeout> | undefined;
  const attempt = () => {
    if (finished) return;
    const active = document.activeElement;
    const found = chip();
    if (found && active === found) return;
    if (!resting(active)) return finish();
    if (!found) return;
    found.focus({ preventScroll: true });
    if (focused) return;
    focused = true;
    clearTimeout(deadline);
    deadline = setTimeout(finish, FOCUS_SETTLE_MS);
  };
  const drawn = new MutationObserver(attempt);
  const focusLeft = (event: FocusEvent) => {
    if (event.relatedTarget) return;
    clearTimeout(next);
    next = setTimeout(attempt);
  };
  const watch = () => {
    if (finished) return;
    drawn.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: [
        'data-calendar-event-id',
        'data-agenda-occurrence',
        'inert',
      ],
    });
    document.addEventListener('focusout', focusLeft);
    attempt();
  };
  // The editor's surfaces restore focus in a task after they unmount, so the
  // chip is focused after them.
  const closing = new MutationObserver(() => {
    if (editor.isConnected) return;
    closing.disconnect();
    next = setTimeout(watch);
  });
  const finish = () => {
    finished = true;
    closing.disconnect();
    drawn.disconnect();
    document.removeEventListener('focusout', focusLeft);
    document.removeEventListener('keydown', finish, true);
    document.removeEventListener('pointerdown', finish, true);
    clearTimeout(deadline);
    clearTimeout(next);
  };
  document.addEventListener('keydown', finish, true);
  document.addEventListener('pointerdown', finish, true);
  deadline = setTimeout(finish, CLOSED_EDITOR_FOCUS_TIMEOUT_MS);
  if (editor.isConnected)
    closing.observe(document.body, { childList: true, subtree: true });
  else next = setTimeout(watch);
}
