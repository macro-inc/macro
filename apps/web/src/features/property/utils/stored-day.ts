import { TZDate } from '@date-fns/tz';
import { isStoredDay } from '../../database/core/cell-date-range';

/**
 * Epoch milliseconds a stored value compares by when a Soup input carries
 * `timeZone`: a date without a time held at 00:00 UTC is its day's midnight
 * in that zone, as the server reads it; `undefined` for any other value,
 * which compares by its instant.
 */
export function wholeDayMidnightIn(
  value: string,
  hasTime: boolean | undefined,
  timeZone: string | null | undefined
): number | undefined {
  if (!timeZone || hasTime || !isStoredDay(value)) return undefined;
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value);
  if (!match) return undefined;
  const midnight = new TZDate(
    Number(match[1]),
    Number(match[2]) - 1,
    Number(match[3]),
    timeZone
  ).getTime();
  return Number.isFinite(midnight) ? midnight : undefined;
}
