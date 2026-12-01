import { formatLocale } from '@app/lib/i18n';
import { format, isValid, parseISO } from 'date-fns';

/** A calendar day as the agent writes one: "2026-11-20". */
const CALENDAR_DAY = /^\d{4}-\d{2}-\d{2}$/;
/** A month as the agent writes one: "2026-11". */
const CALENDAR_MONTH = /^\d{4}-\d{2}$/;

/**
 * The day a label names, at local midnight, if it is a real calendar day here:
 * a day the time zone skipped parses as the next one, so it stays a label.
 */
export function calendarDay(label: string): Date | undefined {
  if (!CALENDAR_DAY.test(label)) return undefined;
  const day = parseISO(label);
  return isValid(day) && format(day, 'uuuu-MM-dd') === label ? day : undefined;
}

/** The first day of the month a "2026-11" label names. */
function calendarMonth(label: string): Date | undefined {
  if (!CALENDAR_MONTH.test(label)) return undefined;
  return calendarDay(`${label}-01`);
}

/**
 * A date as the reader sees it: "Nov 21", with the year when it is not this
 * year ("Nov 21, 2027"). Text that is not an ISO day stays as written, so
 * "Friday" reads "Friday".
 */
export function readableDate(text: string, today = new Date()): string {
  const day = calendarDay(text.trim());
  if (!day) return text;
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
    ...(day.getFullYear() === today.getFullYear() ? {} : { year: 'numeric' }),
  }).format(day);
}

export type MonthLabels = {
  /** Indexes into the labels, in calendar order. */
  order: number[];
  /** What the axis prints for each month, in calendar order. */
  labels: string[];
};

/**
 * Labels that are all months, written "2026-11" or as each month's first day
 * ("2026-11-01"), in calendar order: "Dec 2025", "Jan 2026", or "Sep",
 * "Oct" within this year. Where they span years every month says its year,
 * since an axis prints only some; months of one other year say it on the
 * first. Undefined when the labels are not distinct months.
 */
export function monthLabels(
  labels: readonly string[],
  today = new Date()
): MonthLabels | undefined {
  if (labels.length < 2) return undefined;
  const months = labels.map(
    (label) =>
      calendarMonth(label) ??
      (label.endsWith('-01') ? calendarDay(label) : undefined)
  );
  if (!months.every((month): month is Date => month !== undefined))
    return undefined;
  const keys = months.map((month) => format(month, 'uuuu-MM'));
  if (new Set(keys).size !== keys.length) return undefined;
  const order = labels
    .map((_, index) => index)
    .sort((a, b) => months[a].getTime() - months[b].getTime());
  const thisYear = months.every(
    (month) => month.getFullYear() === today.getFullYear()
  );
  const short = new Intl.DateTimeFormat(formatLocale(), { month: 'short' });
  const withYear = new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    year: 'numeric',
  });
  // An axis prints only some labels, so where months span years each says
  // its year; months of one other year say it on the first.
  const years = new Set(months.map((month) => month.getFullYear())).size;
  const printed = order.map((index, position) => {
    const yearShown = !thisYear && (years > 1 || position === 0);
    return (yearShown ? withYear : short).format(months[index]);
  });
  return { order, labels: printed };
}

/** An ISO day inside text: "from 2026-11-10 to 2026-11-30". */
const DAY_IN_TEXT = /\b\d{4}-\d{2}-\d{2}\b/g;

/** Text with each ISO day in it read as a date: "from Nov 10 to Nov 30". */
export function readableText(text: string, today = new Date()): string {
  return text.replace(DAY_IN_TEXT, (day) => readableDate(day, today));
}
