import { inEnglishWhen, t } from '@app/lib/i18n';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import { addDays, differenceInCalendarDays } from 'date-fns';
import { minutesInDay, minutesInHour } from 'date-fns/constants';
import { type ClockDisplayFormat, formatClockTime } from './clock-format';

/** Granularity of every time picker. */
const SLOT_MINUTES = 15;

/** Noon, in minutes past midnight. */
const NOON_MINUTES = 12 * minutesInHour;

/**
 * Earliest current time (6:00 am) where a bare `12` in a day list reads as
 * noon rather than midnight — the midpoint between the two 12 o'clocks.
 */
const DAYTIME_NOON_START_MINUTES = 6 * minutesInHour;

/**
 * Longest range the end picker offers, matching Google Calendar: one slot
 * short of a full day, so a same-start end time is never listed twice.
 */
const MAX_RANGE_MINUTES = minutesInDay - SLOT_MINUTES;

/** One selectable clock time in a time picker. */
export interface TimeOption {
  /** Listbox key, distinguishing clock times that land on different days. */
  id: string;
  /** Canonical `HH:mm` value. */
  value: string;
  /** Localized clock label. */
  label: string;
  /** Days past the picker's anchor date this option lands on. */
  dayOffset: number;
  /** Muted trailing text, e.g. the duration the option produces. */
  detail?: string;
}

function optionId(dayOffset: number, value: string) {
  return `${dayOffset}|${value}`;
}

export function timeValue(minutesOfDay: number) {
  const hour = Math.floor(minutesOfDay / minutesInHour);
  const minute = minutesOfDay % minutesInHour;
  return `${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}`;
}

/** Minutes past midnight of an `HH:mm` value, or `undefined` when unparsable. */
export function parseTimeValue(value: string): number | undefined {
  const match = /^(\d{1,2}):(\d{2})/.exec(value);
  if (!match) return undefined;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour > 23 || minute > 59) return undefined;
  return hour * minutesInHour + minute;
}

/** Localized clock label for an `HH:mm` value. */
export function formatTimeValue(
  value: string,
  format?: ClockDisplayFormat
): string | undefined {
  const minutesOfDay = parseTimeValue(value);
  if (minutesOfDay === undefined) return undefined;
  const date = new Date(
    2000,
    0,
    1,
    Math.floor(minutesOfDay / minutesInHour),
    minutesOfDay % minutesInHour
  );
  return formatClockTime(date, format);
}

/**
 * Google Calendar's compact duration in the interface language: `30min`,
 * `1h`, `1h 15min` in English. `english` keeps it English for a host that
 * isn't translated yet.
 */
export function formatDuration(minutes: number, english?: boolean): string {
  return inEnglishWhen(english, () => {
    const hours = Math.floor(minutes / minutesInHour);
    const remainder = minutes % minutesInHour;
    if (hours === 0) return t('calendar.durationMinutes', { count: remainder });
    const hoursText = t('calendar.durationHours', { count: hours });
    if (remainder === 0) return hoursText;
    return t('calendar.durationHoursMinutes', {
      hours: hoursText,
      minutes: t('calendar.durationMinutes', { count: remainder }),
    });
  });
}

function timeOption(
  minutesOfDay: number,
  dayOffset: number,
  detail?: string,
  format?: ClockDisplayFormat
) {
  const value = timeValue(minutesOfDay);
  return {
    id: optionId(dayOffset, value),
    value,
    label: formatTimeValue(value, format) ?? value,
    dayOffset,
    ...(detail ? { detail } : {}),
  };
}

function createDayTimeOptions(format?: ClockDisplayFormat): TimeOption[] {
  return Array.from({ length: minutesInDay / SLOT_MINUTES }, (_, index) =>
    timeOption(index * SLOT_MINUTES, 0, undefined, format)
  );
}

export const DAY_TIME_OPTIONS = createDayTimeOptions();
const DAY_TIME_OPTIONS_BY_CLOCK = {
  true: createDayTimeOptions(true),
  false: createDayTimeOptions(false),
  '12-hour': createDayTimeOptions('12-hour'),
  '24-hour': createDayTimeOptions('24-hour'),
};

/** Stable quarter-hour choices in the requested display format. */
export function dayTimeOptions(format?: ClockDisplayFormat): TimeOption[] {
  if (typeof format === 'boolean')
    return DAY_TIME_OPTIONS_BY_CLOCK[format ? 'true' : 'false'];
  return format === undefined
    ? DAY_TIME_OPTIONS
    : DAY_TIME_OPTIONS_BY_CLOCK[format];
}

/**
 * Quarter-hours from 15 minutes to 23h45min after `startTime`, each labelled
 * with the duration it produces (in English when `english`). Options past
 * midnight carry the day offset they land on, so the end date follows the
 * chosen time.
 */
export function endTimeOptions(
  startTime: string,
  format?: ClockDisplayFormat,
  english?: boolean
): TimeOption[] {
  const startMinutes = parseTimeValue(startTime);
  if (startMinutes === undefined) {
    return format === undefined ? DAY_TIME_OPTIONS : dayTimeOptions(format);
  }

  const options: TimeOption[] = [];
  for (
    let duration = SLOT_MINUTES;
    duration <= MAX_RANGE_MINUTES;
    duration += SLOT_MINUTES
  ) {
    const total = startMinutes + duration;
    options.push(
      timeOption(
        total % minutesInDay,
        Math.floor(total / minutesInDay),
        formatDuration(duration, english),
        format
      )
    );
  }
  return options;
}

/** The option a picker highlights for the value it currently holds. */
export function selectedTimeOptionId(value: string, dayOffset = 0) {
  return optionId(dayOffset, value);
}

function normalizeTyped(text: string) {
  return text.toLowerCase().replace(/[\s.]/g, '');
}

/**
 * Clock times a typed entry can mean, in minutes past midnight: `3` is 3 AM
 * or 3 PM, while `3p`, `3:30pm`, `330` and `15:30` name one each. Empty when
 * the entry is no clock time (yet).
 */
export function typedTimeCandidates(text: string): number[] {
  const typed = normalizeTyped(text);
  if (typed === 'noon') return [12 * minutesInHour];
  if (typed === 'midnight') return [0];
  const match = /^(\d{1,2})(?:[:h]?(\d{2}))?(am?|pm?)?$/.exec(typed);
  if (!match) return [];
  const hour = Number(match[1]);
  const minute = Number(match[2] ?? 0);
  const meridiem = match[3];
  if (minute >= minutesInHour) return [];
  if (meridiem) {
    if (hour < 1 || hour > 12) return [];
    const afternoon = meridiem.startsWith('p') ? 12 : 0;
    return [((hour % 12) + afternoon) * minutesInHour + minute];
  }
  if (hour > 23) return [];
  const leadingZero = match[1].length === 2 && match[1].startsWith('0');
  if (hour === 0 || hour > 12 || leadingZero) {
    return [hour * minutesInHour + minute];
  }
  return [
    (hour % 12) * minutesInHour + minute,
    ((hour % 12) + 12) * minutesInHour + minute,
  ];
}

function isFullDayClockOrder(options: TimeOption[]): boolean {
  const first = options[0];
  const last = options.at(-1);
  return (
    first?.value === '00:00' &&
    last?.value === '23:45' &&
    first.dayOffset === last.dayOffset
  );
}

/**
 * Start clock time (in minutes past midnight) of an `endTimeOptions`-ordered
 * list, or `undefined` for full-day or bounded lists.
 */
function endListStartMinutes(options: TimeOption[]): number | undefined {
  if (options.length < 2 || isFullDayClockOrder(options)) return undefined;
  const first = parseTimeValue(options[0]?.value ?? '');
  const last = parseTimeValue(options.at(-1)?.value ?? '');
  if (first === undefined || last === undefined) return undefined;
  const wraps = options[0]?.dayOffset !== options.at(-1)?.dayOffset;
  const gap = (first - last + minutesInDay) % minutesInDay;
  if (!wraps && gap !== 2 * SLOT_MINUTES) return undefined;
  return (first - SLOT_MINUTES + minutesInDay) % minutesInDay;
}

/**
 * Whether a bare 12-hour entry in a full-day list should resolve to PM:
 * `12` means noon in the daytime (from 6:00 am onward, or without a reference)
 * and midnight only in the early-morning hours; other hours keep the current
 * time's half of the day.
 */
function prefersAfternoon(
  hour: number,
  referenceMinutes: number | undefined
): boolean {
  if (hour === 12) {
    return (
      referenceMinutes === undefined ||
      referenceMinutes >= DAYTIME_NOON_START_MINUTES
    );
  }
  return referenceMinutes !== undefined && referenceMinutes >= NOON_MINUTES;
}

function orderedDayCandidates(
  candidates: number[],
  referenceMinutes: number | undefined
): number[] {
  if (candidates.length !== 2) return candidates;
  const [morning, afternoon] = candidates;
  if (morning === undefined || afternoon === undefined) return candidates;
  const hour = Math.floor(morning / minutesInHour) || 12;
  return prefersAfternoon(hour, referenceMinutes)
    ? [afternoon, morning]
    : [morning, afternoon];
}

/**
 * The option to highlight while a time is typed: the first listed time the
 * entry names (an end list's order picks the first match after the start,
 * while a full-day list uses `reference` so bare hours keep the current half
 * of the day and `12` reads as noon in the daytime), else the first whose
 * label or 24-hour value it begins. A complete time no option lists matches
 * nothing.
 */
export function matchTypedTime(
  options: TimeOption[],
  text: string,
  reference?: string
): TimeOption | undefined {
  const rawCandidates = typedTimeCandidates(text);
  const fullDay = isFullDayClockOrder(options);
  const referenceMinutes =
    fullDay && reference !== undefined ? parseTimeValue(reference) : undefined;
  if (rawCandidates.length > 0) {
    if (fullDay && rawCandidates.length === 2) {
      for (const minutes of orderedDayCandidates(
        rawCandidates,
        referenceMinutes
      )) {
        const value = timeValue(minutes);
        const found = options.find((option) => option.value === value);
        if (found) return found;
      }
      return undefined;
    }
    const candidates = rawCandidates.map(timeValue);
    return options.find((option) => candidates.includes(option.value));
  }
  const typed = normalizeTyped(text);
  if (!typed) return undefined;
  const matches = (option: TimeOption) =>
    normalizeTyped(option.label).startsWith(typed) ||
    option.value.startsWith(typed);
  if (fullDay) {
    const partialHour = /^([1-9]|1[0-2])[:h]/.exec(typed);
    if (
      partialHour &&
      prefersAfternoon(Number(partialHour[1]), referenceMinutes)
    ) {
      const afternoon = options.find(
        (option) =>
          (parseTimeValue(option.value) ?? 0) >= NOON_MINUTES && matches(option)
      );
      if (afternoon) return afternoon;
    }
  }
  return options.find(matches);
}

/**
 * The option a typed entry commits to: its match, else the exact time typed
 * (using the same meridiem and day-offset rules as the list it belongs to).
 */
export function typedTimeOption(
  options: TimeOption[],
  text: string,
  format?: ClockDisplayFormat,
  reference?: string
): TimeOption | undefined {
  const matched = matchTypedTime(options, text, reference);
  if (matched) return matched;
  const rawCandidates = typedTimeCandidates(text);
  if (rawCandidates.length === 0) return undefined;
  if (isFullDayClockOrder(options)) {
    const referenceMinutes =
      reference !== undefined ? parseTimeValue(reference) : undefined;
    const [chosen] = orderedDayCandidates(rawCandidates, referenceMinutes);
    return chosen === undefined
      ? undefined
      : timeOption(chosen, options[0]?.dayOffset ?? 0, undefined, format);
  }
  const endStart = endListStartMinutes(options);
  if (endStart !== undefined) {
    const afterStart = (minutes: number) =>
      ((minutes - endStart - 1 + minutesInDay) % minutesInDay) + 1;
    const [soonest] = [...rawCandidates].sort(
      (left, right) => afterStart(left) - afterStart(right)
    );
    if (soonest === undefined) return undefined;
    const dayOffset = soonest <= endStart ? 1 : 0;
    return timeOption(soonest, dayOffset, undefined, format);
  }
  const first = parseTimeValue(options[0]?.value ?? '') ?? 0;
  const after = (minutes: number) =>
    (minutes - first + minutesInDay) % minutesInDay;
  const [soonest] = [...rawCandidates].sort(
    (left, right) => after(left) - after(right)
  );
  return soonest === undefined
    ? undefined
    : timeOption(soonest, 0, undefined, format);
}

/**
 * The text a time field shows while typing: `option`'s label when the entry
 * begins it, so the rest fills in, else `undefined`.
 */
export function completedTypedTime(
  text: string,
  option: TimeOption | undefined
): string | undefined {
  if (!option || !text || option.label.length <= text.length) return undefined;
  const spaced = (value: string) => value.toLowerCase().replace(/\s/g, ' ');
  return spaced(option.label).startsWith(spaced(text))
    ? option.label
    : undefined;
}

export function splitLocalDateTime(value: string) {
  const separator = value.indexOf('T');
  if (separator === -1) return { date: value, time: '' };
  return {
    date: value.slice(0, separator),
    time: value.slice(separator + 1, separator + 6),
  };
}

export function withLocalDate(value: string, date: string) {
  return `${date}T${splitLocalDateTime(value).time}`;
}

export function withLocalTime(value: string, time: string) {
  return `${splitLocalDateTime(value).date}T${time}`;
}

/** Whole days between two `datetime-local` values, counted by calendar date. */
export function dayOffsetBetween(from: string, to: string) {
  const fromDate = parseLocalDate(splitLocalDateTime(from).date);
  const toDate = parseLocalDate(splitLocalDateTime(to).date);
  if (!fromDate || !toDate) return 0;
  return differenceInCalendarDays(toDate, fromDate);
}

/**
 * Whether an end value is close enough to `start` to be described as a
 * duration. Longer spans keep their own end date: their options are plain
 * clock times, since no single day's list can reach them.
 */
export function withinEndTimeWindow(start: string, end: string) {
  const startTime = parseTimeValue(splitLocalDateTime(start).time);
  const endTime = parseTimeValue(splitLocalDateTime(end).time);
  if (startTime === undefined || endTime === undefined) return false;
  const elapsed =
    dayOffsetBetween(start, end) * minutesInDay + endTime - startTime;
  return elapsed <= MAX_RANGE_MINUTES;
}

/**
 * The end value an end-time option resolves to, relative to `start`. A clock
 * time that would land at or before the start rolls into the following day:
 * the picker lists no such option, so this only ever describes a time typed
 * by hand, and an end before its own start is never what the typing meant.
 */
export function endValueFor(
  start: string,
  option: Pick<TimeOption, 'value' | 'dayOffset'>
) {
  const { date, time } = splitLocalDateTime(start);
  const startDate = parseLocalDate(date);
  if (!startDate) return withLocalTime(start, option.value);

  const startMinutes = parseTimeValue(time);
  const optionMinutes = parseTimeValue(option.value);
  const rollsOver =
    option.dayOffset === 0 &&
    startMinutes !== undefined &&
    optionMinutes !== undefined &&
    optionMinutes <= startMinutes;

  const dayOffset = rollsOver ? 1 : option.dayOffset;
  return `${formatLocalDate(addDays(startDate, dayOffset))}T${option.value}`;
}
