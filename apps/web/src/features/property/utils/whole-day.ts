import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  enableWholeDayDates,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { getDefaultTimezone } from '@core/util/cron';
import { type Accessor, createMemo } from 'solid-js';
import { fromCellDate, toCellDate } from '../../database/core/cell-date';
import { isStoredDay } from '../../database/core/cell-date-range';

/**
 * Whether dates without a time are read and written as calendar days held at
 * 00:00 UTC (`enable-whole-day-dates`). Off, and while flags load, every
 * date keeps the instant it is stored at. Read it per value, never at mount.
 */
export function wholeDayDates(): boolean {
  return isFeatureEnabled(enableWholeDayDates);
}

/** `wholeDayDates` as a signal that changes only when the answer does. */
export function useWholeDayDates(): Accessor<boolean> {
  const flag = useFeatureFlag(enableWholeDayDates);
  return createMemo(() => flag().enabled);
}

/**
 * The zone a list sends with its Soup input so the server compares whole
 * days by the viewer's calendar day: the browser's, which local dates are
 * read in. None with whole days off.
 */
export function wholeDayZone(wholeDays: boolean): string | undefined {
  return wholeDays ? getDefaultTimezone() : undefined;
}

/** The local day a stored whole day names, while whole days are on. */
function storedDay(
  value: string,
  hasTime: boolean | undefined,
  wholeDays: boolean
): Date | undefined {
  if (!wholeDays || hasTime || !isStoredDay(value)) return undefined;
  return fromCellDate(value) ?? undefined;
}

/**
 * The date a stored value shows. With whole days on, a date without a time
 * held at 00:00 UTC is that calendar day, at local midnight, as date cells
 * read it; everything else is its instant.
 */
export function readStoredDate(
  value: string,
  hasTime: boolean | undefined,
  wholeDays = wholeDayDates()
): Date {
  return storedDay(value, hasTime, wholeDays) ?? new Date(value);
}

/**
 * `readStoredDate` as an instant string, for code that compares stored
 * strings; any value it does not read as a whole day comes back unchanged.
 */
export function storedDateInstant(
  value: string,
  hasTime: boolean | undefined,
  wholeDays = wholeDayDates()
): string {
  return storedDay(value, hasTime, wholeDays)?.toISOString() ?? value;
}

/**
 * The instant a date is stored at. With whole days on, a date without a time
 * is 00:00 UTC of its local calendar day, the form date cells store; a timed
 * date, and every date with whole days off, is its own instant.
 */
export function writeStoredDate(
  date: Date,
  hasTime: boolean | undefined,
  wholeDays = wholeDayDates()
): string {
  return wholeDays && !hasTime ? toCellDate(date) : date.toISOString();
}
