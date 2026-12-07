import { formatDateValue, parseDateValue } from '@ui/utils/date';

/** A day before `min` or after `max` (`YYYY-MM-DD`, inclusive; invalid
 * bounds are ignored), as DatePicker bounds its days. */
export function dayOutsideBounds(
  date: Date,
  min: string | undefined,
  max: string | undefined
) {
  const value = formatDateValue(date);
  if (min && parseDateValue(min) && value < min) return true;
  return !!max && !!parseDateValue(max) && value > max;
}

/** Day markers from the page's JSON: `YYYY-MM-DD` to CSS colors; anything
 * else is dropped. */
export function readMarkers(
  markers: unknown
): ReadonlyMap<string, readonly string[]> | undefined {
  if (!markers || typeof markers !== 'object' || Array.isArray(markers))
    return undefined;
  const days = Object.entries(markers).flatMap(
    ([day, colors]): [string, string[]][] => {
      if (!parseDateValue(day) || !Array.isArray(colors)) return [];
      const valid = colors.filter(
        (color): color is string => typeof color === 'string'
      );
      return valid.length > 0 ? [[day, valid]] : [];
    }
  );
  return new Map(days);
}
