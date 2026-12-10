import { tabbable } from 'tabbable';
import type { ComposerReturnFocus } from '../core/composer-session';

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

/**
 * Finds the active rendered chip or agenda row for `eventId` inside `root`,
 * skipping chips on inert background pages.
 */
export function findCalendarEventChip(
  root: ParentNode | undefined,
  eventId: string
): HTMLElement | undefined {
  if (!root) return undefined;
  for (const chip of root.querySelectorAll<HTMLElement>(
    '[data-calendar-event-id]'
  )) {
    if (chip.dataset.calendarEventId === eventId && !chip.closest('[inert]')) {
      return chip;
    }
  }
  for (const row of root.querySelectorAll<HTMLElement>(
    '[data-agenda-occurrence]'
  )) {
    if (row.dataset.agendaOccurrence === eventId && !row.closest('[inert]')) {
      return row.querySelector<HTMLElement>('button') ?? undefined;
    }
  }
  return undefined;
}
