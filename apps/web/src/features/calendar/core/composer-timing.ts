import { addMinutes, startOfHour } from 'date-fns';

/** The grid's snap and a phone slot tap: a quarter hour. */
export const CALENDAR_SLOT_MINUTES = 15;

/** New drafts start on the next half hour. */
export const DRAFT_START_BOUNDARY_MINUTES = 30;

/** A draft from the New menu lasts half an hour. */
export const NEW_DRAFT_MINUTES = 30;

/** An all-day draft turned timed lasts an hour. */
export const TIMED_DRAFT_MINUTES = 60;

/** The next half-hour boundary after `reference`. */
export function nextDraftStart(reference: Date): Date {
  const boundary =
    reference.getMinutes() < DRAFT_START_BOUNDARY_MINUTES
      ? DRAFT_START_BOUNDARY_MINUTES
      : 2 * DRAFT_START_BOUNDARY_MINUTES;
  return addMinutes(startOfHour(reference), boundary);
}
