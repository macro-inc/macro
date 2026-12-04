import { TZDate } from '@date-fns/tz';
import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import type { TemplateDates } from '@service-storage/generated/schemas/templateDates';

/** Draft-local rules and their original calendar-day anchor. */
export type TemplateDateSnapshot = { dates?: TemplateDates; appliedAt: string };
export type ResolvedTemplateDates = {
  start: Date | null;
  due: Date | null;
};

/** Calendar arithmetic follows the user's zone, including midnight and DST boundaries. */
export function addTemplateDays(
  anchor: Date,
  days: number,
  timeZone: string
): Date {
  const date = new TZDate(anchor, timeZone);
  date.setHours(0, 0, 0, 0);
  date.setDate(date.getDate() + days);
  return new Date(date.getTime());
}

/** Compare local calendar labels, not elapsed 24-hour periods. */
export function templateDayOffset(
  date: Date,
  anchor: Date,
  timeZone: string
): number {
  const day = (value: Date) => {
    const zoned = new TZDate(value, timeZone);
    return Date.UTC(zoned.getFullYear(), zoned.getMonth(), zoned.getDate());
  };
  return Math.round((day(date) - day(anchor)) / 86_400_000);
}

function resolveDate(
  value: TemplateDate | null | undefined,
  anchor: Date,
  timeZone: string
): Date | null {
  if (!value) return null;
  if (value.type === 'relative')
    return addTemplateDays(anchor, value.days, timeZone);
  const [year, month, day] = value.date.split('-').map(Number);
  return new Date(new TZDate(year, month - 1, day, timeZone).getTime());
}

/** Fixed defaults store calendar labels, not UTC instants. */
export function fixedTemplateDate(
  value: Date | null,
  timeZone: string
): TemplateDate | null {
  if (!value) return null;
  const date = new TZDate(value, timeZone);
  return {
    type: 'fixed',
    date: `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`,
  };
}

/** An explicit draft start overrides only the anchor, never the stored template. */
export function resolveTemplateDates(
  dates: TemplateDates,
  appliedAt: Date,
  timeZone: string,
  draftStart?: Date | null,
  dueFromApplyDate = false
): ResolvedTemplateDates {
  const start =
    draftStart === undefined
      ? resolveDate(dates.start, appliedAt, timeZone)
      : draftStart;
  const dueAnchor = dueFromApplyDate ? appliedAt : (start ?? appliedAt);
  return { start, due: resolveDate(dates.due, dueAnchor, timeZone) };
}

/** New authoring captures concrete picks as relative whole-day offsets. */
export function captureTemplateDates(
  dates: ResolvedTemplateDates,
  appliedAt: Date,
  timeZone: string
): TemplateDates {
  return {
    start: dates.start
      ? {
          type: 'relative',
          days: templateDayOffset(dates.start, appliedAt, timeZone),
        }
      : null,
    due: dates.due
      ? {
          type: 'relative',
          days: templateDayOffset(
            dates.due,
            dates.start ?? appliedAt,
            timeZone
          ),
        }
      : null,
  };
}
