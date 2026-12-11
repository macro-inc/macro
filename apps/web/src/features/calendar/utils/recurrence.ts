import {
  formatLocale,
  inEnglish,
  type PluralKey,
  type TranslationKey,
  t,
} from '@app/lib/i18n';
import { TZDateMini } from '@date-fns/tz';
import { format, parseISO } from 'date-fns';
import type { CalendarEvent } from '../types';

const POSITIVE_INTEGER_REGEX = /^\d+$/;
const BYDAY_VALUE_REGEX = /^([+-]?\d{1,2})?(MO|TU|WE|TH|FR|SA|SU)$/i;
const RECURRENCE_DATE_REGEX = /^(\d{4})-?(\d{2})-?(\d{2})/;

const RECURRENCE_FREQUENCIES = [
  'SECONDLY',
  'MINUTELY',
  'HOURLY',
  'DAILY',
  'WEEKLY',
  'MONTHLY',
  'YEARLY',
] as const;

const WEEKDAYS = {
  MO: { day: 1 },
  TU: { day: 2 },
  WE: { day: 3 },
  TH: { day: 4 },
  FR: { day: 5 },
  SA: { day: 6 },
  SU: { day: 7 },
} as const;

const WORKWEEK_CODES = ['MO', 'TU', 'WE', 'TH', 'FR'] as const;

type ParsedRecurrenceFrequency = (typeof RECURRENCE_FREQUENCIES)[number];
type ParsedWeekdayCode = keyof typeof WEEKDAYS;

/** One weekday selector from an RFC 5545 `BYDAY` rule. */
interface RecurrenceWeekday {
  /** Weekday code such as `MO` or `FR`. */
  weekday: ParsedWeekdayCode;
  /** Positional selector such as `1` for first or `-1` for last. */
  ordinal?: number;
}

/** The recurrence fields used by the calendar event details UI. */
interface ParsedRecurrenceRule {
  /** RFC 5545 recurrence frequency, when supported. */
  frequency?: ParsedRecurrenceFrequency;
  /** Frequency interval. Defaults to one. */
  interval: number;
  /** Weekday selectors. */
  byDay: RecurrenceWeekday[];
  /** Days of the month, including negative values counted from the end. */
  byMonthDay: number[];
  /** One-based month numbers. */
  byMonth: number[];
  /** Maximum number of occurrences. */
  count?: number;
  /** Raw RFC 5545 recurrence end value. */
  until?: string;
  /** Picks its days by a part the wording leaves out (BYYEARDAY, BYWEEKNO, BYSETPOS). */
  picksDaysOtherwise: boolean;
}

/** Parsed recurrence metadata from an event's raw recurrence properties. */
export interface ParsedRecurrenceLines {
  /** Whether an `RRULE` property was present, even if it was malformed. */
  hasRecurrenceRule: boolean;
  /** First parsed recurrence rule. */
  rule?: ParsedRecurrenceRule;
  /** Explicitly included recurrence dates. */
  additionalDates: string[];
  /** Explicitly excluded recurrence dates. */
  excludedDates: string[];
}

function parsePositiveInteger(value: string | undefined) {
  if (!value || !POSITIVE_INTEGER_REGEX.test(value)) return undefined;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : undefined;
}

function parseIntegerList(
  value: string | undefined,
  isValid: (value: number) => boolean
) {
  if (!value) return [];

  return value
    .split(',')
    .map((part) => Number(part))
    .filter((part) => Number.isInteger(part) && isValid(part));
}

function parseByDay(value: string | undefined): RecurrenceWeekday[] {
  if (!value) return [];

  return value.split(',').flatMap((part) => {
    const match = BYDAY_VALUE_REGEX.exec(part.trim());
    if (!match) return [];

    const weekday = match[2]?.toUpperCase() as ParsedWeekdayCode;
    const ordinal = match[1] === undefined ? undefined : Number(match[1]);
    if (ordinal === 0 || (ordinal !== undefined && Math.abs(ordinal) > 53)) {
      return [];
    }

    return [{ weekday, ordinal }];
  });
}

function parseRule(value: string): ParsedRecurrenceRule {
  const fields = new Map<string, string>();
  for (const part of value.split(';')) {
    const separator = part.indexOf('=');
    if (separator < 1) continue;
    fields.set(
      part.slice(0, separator).trim().toUpperCase(),
      part.slice(separator + 1).trim()
    );
  }

  const rawFrequency = fields.get('FREQ')?.toUpperCase();
  const frequency = RECURRENCE_FREQUENCIES.find(
    (candidate) => candidate === rawFrequency
  );

  return {
    frequency,
    interval: parsePositiveInteger(fields.get('INTERVAL')) ?? 1,
    byDay: parseByDay(fields.get('BYDAY')),
    byMonthDay: parseIntegerList(
      fields.get('BYMONTHDAY'),
      (day) => day !== 0 && day >= -31 && day <= 31
    ),
    byMonth: parseIntegerList(
      fields.get('BYMONTH'),
      (month) => month >= 1 && month <= 12
    ),
    count: parsePositiveInteger(fields.get('COUNT')),
    until: fields.get('UNTIL') || undefined,
    picksDaysOtherwise: ['BYYEARDAY', 'BYWEEKNO', 'BYSETPOS'].some((part) =>
      fields.has(part)
    ),
  };
}

function addDateValues(target: Set<string>, value: string) {
  for (const date of value.split(',')) {
    const trimmed = date.trim();
    if (trimmed) target.add(trimmed);
  }
}

/** Parses raw `RRULE`, `RDATE`, and `EXDATE` properties. */
export function parseRecurrenceLines(lines: string[]): ParsedRecurrenceLines {
  let hasRecurrenceRule = false;
  let rule: ParsedRecurrenceRule | undefined;
  const additionalDates = new Set<string>();
  const excludedDates = new Set<string>();

  for (const rawLine of lines) {
    const separator = rawLine.indexOf(':');
    if (separator < 1) continue;

    const property = rawLine
      .slice(0, separator)
      .split(';', 1)[0]
      ?.trim()
      .toUpperCase();
    const value = rawLine.slice(separator + 1).trim();

    if (property === 'RRULE') {
      hasRecurrenceRule = true;
      if (!rule) rule = parseRule(value);
    } else if (property === 'RDATE') {
      addDateValues(additionalDates, value);
    } else if (property === 'EXDATE') {
      addDateValues(excludedDates, value);
    }
  }

  return {
    hasRecurrenceRule,
    rule,
    additionalDates: [...additionalDates],
    excludedDates: [...excludedDates],
  };
}

/** The locales a description writes its words and its end date for. */
interface DescriptionLocales {
  /** Weekday and month names, lists, and the plural rules ordinals follow. */
  words: string;
  /** The end date of a rule with `UNTIL`. */
  dates: Intl.LocalesArgument;
}

/**
 * English words, with the browser's date format, as the schedule line's
 * English variant has.
 */
const ENGLISH_LOCALES: DescriptionLocales = { words: 'en', dates: undefined };

function interfaceLocales(): DescriptionLocales {
  const locale = formatLocale();
  return { words: locale, dates: locale };
}

const FREQUENCY_WORDS = {
  SECONDLY: {
    once: 'calendar.recurrenceEverySecond',
    every: 'calendar.recurrenceEverySeconds',
  },
  MINUTELY: {
    once: 'calendar.recurrenceEveryMinute',
    every: 'calendar.recurrenceEveryMinutes',
  },
  HOURLY: {
    once: 'calendar.recurrenceHourly',
    every: 'calendar.recurrenceEveryHours',
  },
  DAILY: {
    once: 'calendar.recurrenceDaily',
    every: 'calendar.recurrenceEveryDays',
  },
  WEEKLY: {
    once: 'calendar.recurrenceWeekly',
    every: 'calendar.recurrenceEveryWeeks',
  },
  MONTHLY: {
    once: 'calendar.recurrenceMonthly',
    every: 'calendar.recurrenceEveryMonths',
  },
  YEARLY: {
    once: 'calendar.recurrenceYearly',
    every: 'calendar.recurrenceEveryYears',
  },
} as const satisfies Record<
  ParsedRecurrenceFrequency,
  { once: TranslationKey; every: PluralKey }
>;

/**
 * A weekday counted in its month or year ("the first Monday"), one message
 * per weekday and count, for the counts Google and Outlook offer: languages
 * agree the count with the weekday's gender and case. Other counts use
 * `recurrenceNthWeekday`.
 */
const WEEKDAY_POSITIONS: Record<
  ParsedWeekdayCode,
  Partial<Record<number, TranslationKey>>
> = {
  MO: {
    1: 'calendar.recurrenceFirstMonday',
    2: 'calendar.recurrenceSecondMonday',
    3: 'calendar.recurrenceThirdMonday',
    4: 'calendar.recurrenceFourthMonday',
    [-1]: 'calendar.recurrenceLastMonday',
  },
  TU: {
    1: 'calendar.recurrenceFirstTuesday',
    2: 'calendar.recurrenceSecondTuesday',
    3: 'calendar.recurrenceThirdTuesday',
    4: 'calendar.recurrenceFourthTuesday',
    [-1]: 'calendar.recurrenceLastTuesday',
  },
  WE: {
    1: 'calendar.recurrenceFirstWednesday',
    2: 'calendar.recurrenceSecondWednesday',
    3: 'calendar.recurrenceThirdWednesday',
    4: 'calendar.recurrenceFourthWednesday',
    [-1]: 'calendar.recurrenceLastWednesday',
  },
  TH: {
    1: 'calendar.recurrenceFirstThursday',
    2: 'calendar.recurrenceSecondThursday',
    3: 'calendar.recurrenceThirdThursday',
    4: 'calendar.recurrenceFourthThursday',
    [-1]: 'calendar.recurrenceLastThursday',
  },
  FR: {
    1: 'calendar.recurrenceFirstFriday',
    2: 'calendar.recurrenceSecondFriday',
    3: 'calendar.recurrenceThirdFriday',
    4: 'calendar.recurrenceFourthFriday',
    [-1]: 'calendar.recurrenceLastFriday',
  },
  SA: {
    1: 'calendar.recurrenceFirstSaturday',
    2: 'calendar.recurrenceSecondSaturday',
    3: 'calendar.recurrenceThirdSaturday',
    4: 'calendar.recurrenceFourthSaturday',
    [-1]: 'calendar.recurrenceLastSaturday',
  },
  SU: {
    1: 'calendar.recurrenceFirstSunday',
    2: 'calendar.recurrenceSecondSunday',
    3: 'calendar.recurrenceThirdSunday',
    4: 'calendar.recurrenceFourthSunday',
    [-1]: 'calendar.recurrenceLastSunday',
  },
};

const ORDINAL_WORDS: Partial<Record<number, TranslationKey>> = {
  5: 'calendar.recurrenceFifth',
  [-2]: 'calendar.recurrenceSecondToLast',
  [-3]: 'calendar.recurrenceThirdToLast',
  [-4]: 'calendar.recurrenceFourthToLast',
  [-5]: 'calendar.recurrenceFifthToLast',
};

/**
 * A day of the month as an ordinal ("1st", "2nd"), one message per ordinal
 * category of the language (`Intl.PluralRules` with `type: 'ordinal'`),
 * which `t`'s plurals don't choose by.
 */
const MONTH_DAY_FORMS: Partial<Record<Intl.LDMLPluralRule, TranslationKey>> = {
  one: 'calendar.recurrenceMonthDayOne',
  two: 'calendar.recurrenceMonthDayTwo',
  few: 'calendar.recurrenceMonthDayFew',
};

const ordinalRules = new Map<string, Intl.PluralRules>();

function monthDayNumber(day: number, locale: string) {
  let rules = ordinalRules.get(locale);
  if (!rules) {
    rules = new Intl.PluralRules(locale, { type: 'ordinal' });
    ordinalRules.set(locale, rules);
  }
  const key =
    MONTH_DAY_FORMS[rules.select(day)] ?? 'calendar.recurrenceMonthDayOther';
  return t(key, { day });
}

function formatBaseFrequency(
  frequency: ParsedRecurrenceFrequency,
  interval: number
) {
  const words = FREQUENCY_WORDS[frequency];
  return interval > 1 ? t(words.every, { count: interval }) : t(words.once);
}

function ordinalWord(value: number, locale: string) {
  const word = ORDINAL_WORDS[value];
  if (word) return t(word);
  const number = monthDayNumber(Math.abs(value), locale);
  return value > 0
    ? number
    : t('calendar.recurrenceNthToLast', { ordinal: number });
}

function listFormatter(locale: string) {
  return new Intl.ListFormat(locale, { style: 'long', type: 'conjunction' });
}

function sortedByDays(byDay: RecurrenceWeekday[]) {
  return byDay.toSorted(
    (first, second) =>
      WEEKDAYS[first.weekday].day - WEEKDAYS[second.weekday].day ||
      (first.ordinal ?? 0) - (second.ordinal ?? 0)
  );
}

function isWorkweek(byDay: RecurrenceWeekday[]) {
  if (byDay.some((day) => day.ordinal !== undefined)) return false;
  const weekdays = new Set(byDay.map((day) => day.weekday));
  return (
    weekdays.size === WORKWEEK_CODES.length &&
    WORKWEEK_CODES.every((weekday) => weekdays.has(weekday))
  );
}

const weekdayFormatters = new Map<string, Intl.DateTimeFormat>();

/** The weekday's name in `locale`; January 1, 2024 was a Monday. */
function weekdayName(weekday: ParsedWeekdayCode, locale: string) {
  let formatter = weekdayFormatters.get(locale);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat(locale, {
      weekday: 'long',
      timeZone: 'UTC',
    });
    weekdayFormatters.set(locale, formatter);
  }
  return formatter.format(new Date(Date.UTC(2024, 0, WEEKDAYS[weekday].day)));
}

/** A repeat dialog's weekday toggles in `locale`, Sunday first: each day's name and its one-letter face. */
export function weekdayChoices(locale: string) {
  const narrow = new Intl.DateTimeFormat(locale, {
    weekday: 'narrow',
    timeZone: 'UTC',
  });
  return WEEKDAY_CODES.map((code) => ({
    code,
    label: weekdayName(code, locale),
    shortLabel: narrow.format(new Date(Date.UTC(2024, 0, WEEKDAYS[code].day))),
  }));
}

function weekdayLabel({ weekday, ordinal }: RecurrenceWeekday, locale: string) {
  const name = weekdayName(weekday, locale);
  if (ordinal === undefined) return name;
  const position = WEEKDAY_POSITIONS[weekday][ordinal];
  if (position) return t(position);
  return t('calendar.recurrenceNthWeekday', {
    ordinal: ordinalWord(ordinal, locale),
    weekday: name,
  });
}

function formatByDay(byDay: RecurrenceWeekday[], locale: string) {
  return listFormatter(locale).format(
    sortedByDays(byDay).map((day) => weekdayLabel(day, locale))
  );
}

function formatMonthDays(days: number[], locale: string) {
  const labels = days.map((day) => {
    if (day > 0) return monthDayNumber(day, locale);
    if (day === -1) return t('calendar.recurrenceLastDay');
    return t('calendar.recurrenceDayFromLast', {
      ordinal: ordinalWord(day, locale),
    });
  });
  return listFormatter(locale).format(labels);
}

function formatMonths(months: number[], locale: string) {
  const formatter = new Intl.DateTimeFormat(locale, {
    month: 'long',
    timeZone: 'UTC',
  });
  return listFormatter(locale).format(
    months.map((month) => formatter.format(new Date(Date.UTC(2020, month - 1))))
  );
}

/**
 * "January 1", or undefined for a day the month never has (February 30).
 * 2020 is a leap year, so February 29 formats too.
 */
function formatMonthAndDay(month: number, day: number, locale: string) {
  const date = new Date(Date.UTC(2020, month - 1, day));
  if (date.getUTCMonth() !== month - 1) return undefined;
  return new Intl.DateTimeFormat(locale, {
    month: 'long',
    day: 'numeric',
    timeZone: 'UTC',
  }).format(date);
}

function formatRuleDetails(rule: ParsedRecurrenceRule, locale: string) {
  const frequency = rule.frequency;
  if (!frequency) return undefined;

  if (
    rule.interval === 1 &&
    (frequency === 'DAILY' || frequency === 'WEEKLY') &&
    isWorkweek(rule.byDay)
  ) {
    return t('calendar.recurrenceEveryWeekday');
  }

  const base = formatBaseFrequency(frequency, rule.interval);
  const days = rule.byDay.length > 0 ? formatByDay(rule.byDay, locale) : '';
  const counted = rule.byDay.some((day) => day.ordinal !== undefined);
  const onDays = () =>
    t(counted ? 'calendar.recurrenceOnNthDays' : 'calendar.recurrenceOnDays', {
      base,
      days,
    });
  const onMonthDays = () =>
    t('calendar.recurrenceOnMonthDays', {
      base,
      days: formatMonthDays(rule.byMonthDay, locale),
    });

  if ((frequency === 'WEEKLY' || frequency === 'DAILY') && days) {
    return onDays();
  }

  if (frequency === 'MONTHLY') {
    if (rule.byMonthDay.length > 0) return onMonthDays();
    if (days) return onDays();
  }

  if (frequency === 'YEARLY') {
    const months =
      rule.byMonth.length > 0 ? formatMonths(rule.byMonth, locale) : '';
    const monthDay = rule.byMonthDay[0];
    const month = rule.byMonth[0];

    if (months && monthDay !== undefined) {
      const date =
        rule.byMonth.length === 1 && month !== undefined && monthDay > 0
          ? formatMonthAndDay(month, monthDay, locale)
          : undefined;
      if (date) return t('calendar.recurrenceOnDate', { base, date });
      if (monthDay === -1) {
        return t('calendar.recurrenceOnLastDayOf', { base, months });
      }
      return t('calendar.recurrenceOnDayIn', { base, day: monthDay, months });
    }
    if (months && days) {
      return t(
        counted
          ? 'calendar.recurrenceOnNthDaysIn'
          : 'calendar.recurrenceOnDaysIn',
        { base, days, months }
      );
    }
    if (months) return t('calendar.recurrenceInMonths', { base, months });
    if (days) return onDays();
    if (rule.byMonthDay.length > 0) return onMonthDays();
  }

  return base;
}

function parseUntilDate(value: string) {
  const match = RECURRENCE_DATE_REGEX.exec(value);
  if (!match) return undefined;

  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const date = new Date(Date.UTC(year, month - 1, day));
  return date.getUTCFullYear() === year &&
    date.getUTCMonth() === month - 1 &&
    date.getUTCDate() === day
    ? date
    : undefined;
}

/** Options for formatting a recurrence description. */
export interface RecurrenceDescriptionOptions {
  /**
   * Where the series starts, in the zone its rule is expressed in. A weekly
   * rule without BYDAY repeats on this weekday, and a yearly rule with no day
   * or month on this date (RFC 5545), so the description names them, as the
   * composer's presets do.
   */
  start?: Date;
}

function withImpliedDays(
  rule: ParsedRecurrenceRule,
  start: Date | undefined
): ParsedRecurrenceRule {
  if (
    !start ||
    Number.isNaN(start.getTime()) ||
    rule.byDay.length > 0 ||
    rule.picksDaysOtherwise
  ) {
    return rule;
  }
  if (rule.frequency === 'WEEKLY') {
    return {
      ...rule,
      byDay: [{ weekday: WEEKDAY_CODES[start.getDay()] as WeekdayCode }],
    };
  }
  if (
    rule.frequency === 'YEARLY' &&
    rule.byMonth.length === 0 &&
    rule.byMonthDay.length === 0
  ) {
    return {
      ...rule,
      byMonth: [start.getMonth() + 1],
      byMonthDay: [start.getDate()],
    };
  }
  return rule;
}

/**
 * The description of parsed recurrence lines. `zone` names the time zone the
 * rule is worded in, when it isn't the reader's.
 */
function describeRecurrence(
  parsed: ParsedRecurrenceLines,
  start: Date | undefined,
  locales: DescriptionLocales,
  zone?: string
): string | undefined {
  const rule = parsed.rule
    ? formatRuleDetails(withImpliedDays(parsed.rule, start), locales.words)
    : undefined;
  let description =
    rule && zone ? t('calendar.recurrenceInZone', { rule, zone }) : rule;

  if (!description && parsed.additionalDates.length > 0) {
    description = t('calendar.recurrenceOnlyAdditionalDates', {
      count: parsed.additionalDates.length,
    });
  }

  if (!description && parsed.hasRecurrenceRule) {
    description = t('calendar.recurrenceRecurring');
  }
  if (!description) return undefined;

  const suffixes: string[] = [];
  if (parsed.rule?.count) {
    suffixes.push(
      t('calendar.recurrenceOccurrenceCount', { count: parsed.rule.count })
    );
  }
  if (parsed.rule?.until) {
    const until = parseUntilDate(parsed.rule.until);
    if (until) {
      suffixes.push(
        t('calendar.recurrenceUntil', {
          date: new Intl.DateTimeFormat(locales.dates, {
            month: 'long',
            day: 'numeric',
            year: 'numeric',
            timeZone: 'UTC',
          }).format(until),
        })
      );
    }
  }
  if (parsed.rule && parsed.additionalDates.length > 0) {
    suffixes.push(
      t('calendar.recurrenceAdditionalDates', {
        count: parsed.additionalDates.length,
      })
    );
  }
  if (parsed.excludedDates.length > 0) {
    suffixes.push(
      t('calendar.recurrenceExceptions', {
        count: parsed.excludedDates.length,
      })
    );
  }

  return [description, ...suffixes].join(' · ');
}

/**
 * How recurrence lines repeat, in the interface language: "Weekly on
 * Wednesday · 3 occurrences".
 */
export function formatRecurrenceDescription(
  lines: string[],
  options: RecurrenceDescriptionOptions = {}
): string | undefined {
  return describeRecurrence(
    parseRecurrenceLines(lines),
    options.start,
    interfaceLocales()
  );
}

/**
 * The same description in English: for surfaces not translated yet, which
 * must not mix languages, and for emails sent to other people.
 */
export function formatRecurrenceDescriptionInEnglish(
  lines: string[],
  options: RecurrenceDescriptionOptions = {}
): string | undefined {
  return inEnglish(() =>
    describeRecurrence(
      parseRecurrenceLines(lines),
      options.start,
      ENGLISH_LOCALES
    )
  );
}

/** Weekday codes in RFC 5545 order for a Sunday-first chip row. */
export const WEEKDAY_CODES = [
  'SU',
  'MO',
  'TU',
  'WE',
  'TH',
  'FR',
  'SA',
] as const;

export type WeekdayCode = (typeof WEEKDAY_CODES)[number];

const WORKWEEK: readonly WeekdayCode[] = ['MO', 'TU', 'WE', 'TH', 'FR'];

export type RecurrenceFrequency = 'DAILY' | 'WEEKLY' | 'MONTHLY' | 'YEARLY';

/** How a recurrence ends. */
type RecurrenceEnds =
  | { kind: 'never' }
  | { kind: 'on'; date: string }
  | { kind: 'after'; count: number };

/** The recurrence shapes the editor can express and round-trip. */
export interface RecurrenceConfig {
  frequency: RecurrenceFrequency;
  /** Every N frequency units; 1 is omitted from the rule. */
  interval: number;
  /** Weekly-only weekday selectors. */
  byDay: WeekdayCode[];
  /** Monthly-only positional weekday, e.g. first Friday = `{ 1, FR }`. */
  monthlyByDay?: { ordinal: number; weekday: WeekdayCode };
  ends: RecurrenceEnds;
}

const NEVER: RecurrenceEnds = { kind: 'never' };

/**
 * RFC 5545 `UNTIL` closing an inclusive local end date, Google-style:
 * all-day rules carry the plain date, timed rules the local end-of-day
 * instant rendered in UTC.
 */
function untilValue(date: string, allDay: boolean, timeZone?: string) {
  if (allDay) return date.replaceAll('-', '');
  const [year, month, day] = date.split('-').map(Number);
  const endOfDay =
    timeZone && year !== undefined && month !== undefined && day !== undefined
      ? new TZDateMini(year, month - 1, day, 23, 59, 59, timeZone)
      : new Date(`${date}T23:59:59`);
  return `${endOfDay.toISOString().slice(0, 19).replaceAll(/[-:]/g, '')}Z`;
}

/** The local calendar date a stored `UNTIL` value ends on (inclusive). */
function untilDate(value: string, timeZone?: string): string | undefined {
  const match = value.match(
    /^(\d{4})-?(\d{2})-?(\d{2})(?:T(\d{2}):?(\d{2}):?(\d{2})Z)?$/
  );
  if (!match) return undefined;
  if (match[4] === undefined) return `${match[1]}-${match[2]}-${match[3]}`;
  const instant = new Date(
    Date.UTC(
      Number(match[1]),
      Number(match[2]) - 1,
      Number(match[3]),
      Number(match[4]),
      Number(match[5]),
      Number(match[6])
    )
  );
  return format(
    timeZone ? TZDateMini.tz(timeZone, instant) : instant,
    'yyyy-MM-dd'
  );
}

/** Validate editable recurrence fields before applying a staged choice. */
export function isValidRecurrenceConfig(config: RecurrenceConfig): boolean {
  if (!Number.isInteger(config.interval) || config.interval < 1) return false;
  if (config.frequency === 'WEEKLY' && config.byDay.length === 0) return false;
  if (config.ends.kind === 'on') return config.ends.date !== '';
  if (config.ends.kind === 'after')
    return Number.isInteger(config.ends.count) && config.ends.count >= 1;
  return true;
}

/** Serialize a config into a single-`RRULE` recurrence property list. */
export function buildRecurrenceLines(
  config: RecurrenceConfig,
  allDay: boolean,
  timeZone?: string
): string[] {
  const parts = [`FREQ=${config.frequency}`];
  if (config.interval > 1) {
    parts.push(`INTERVAL=${config.interval}`);
  }
  if (config.frequency === 'WEEKLY' && config.byDay.length > 0) {
    const ordered = WEEKDAY_CODES.filter((code) => config.byDay.includes(code));
    parts.push(`BYDAY=${ordered.join(',')}`);
  }
  if (config.frequency === 'MONTHLY' && config.monthlyByDay) {
    parts.push(
      `BYDAY=${config.monthlyByDay.ordinal}${config.monthlyByDay.weekday}`
    );
  }
  if (config.ends.kind === 'on') {
    parts.push(`UNTIL=${untilValue(config.ends.date, allDay, timeZone)}`);
  } else if (config.ends.kind === 'after') {
    parts.push(`COUNT=${config.ends.count}`);
  }
  return [`RRULE:${parts.join(';')}`];
}

/** Rezone an inclusive end date without dropping provider-only RRULE fields. */
export function rezoneRecurrenceUntil(
  lines: string[],
  date: string,
  allDay: boolean,
  timeZone: string
): string[] {
  const value = untilValue(date, allDay, timeZone);
  return lines.map((line) => {
    const separator = line.indexOf(':');
    const property = line
      .slice(0, separator)
      .split(';', 1)[0]
      ?.trim()
      .toUpperCase();
    if (separator < 0 || property !== 'RRULE') return line;
    const fields = line
      .slice(separator + 1)
      .split(';')
      .map((field) => {
        const equals = field.indexOf('=');
        if (field.slice(0, equals).trim().toUpperCase() !== 'UNTIL')
          return field;
        return `${field.slice(0, equals + 1)}${value}`;
      });
    return `${line.slice(0, separator + 1)}${fields.join(';')}`;
  });
}

/**
 * Parse recurrence properties into an editable config. Returns `undefined`
 * for rules the editor cannot round-trip (extra dates, exclusions, or
 * selectors beyond its vocabulary), which the UI keeps untouched instead.
 */
export function parseRecurrenceConfig(
  lines: string[],
  timeZone?: string
): RecurrenceConfig | undefined {
  if (lines.length === 0) return undefined;
  const parsed = parseRecurrenceLines(lines);
  const rule = parsed.rule;
  if (
    !rule ||
    parsed.additionalDates.length > 0 ||
    parsed.excludedDates.length > 0 ||
    lines.length > 1
  ) {
    return undefined;
  }
  if (
    rule.frequency !== 'DAILY' &&
    rule.frequency !== 'WEEKLY' &&
    rule.frequency !== 'MONTHLY' &&
    rule.frequency !== 'YEARLY'
  ) {
    return undefined;
  }
  if (rule.byMonthDay.length > 0 || rule.byMonth.length > 0) {
    return undefined;
  }
  if (rule.count !== undefined && rule.until !== undefined) {
    return undefined;
  }

  let byDay: WeekdayCode[] = [];
  let monthlyByDay: RecurrenceConfig['monthlyByDay'];
  if (rule.byDay.length > 0) {
    if (rule.frequency === 'WEEKLY') {
      if (rule.byDay.some((day) => day.ordinal !== undefined)) {
        return undefined;
      }
      byDay = rule.byDay.map((day) => day.weekday);
    } else if (rule.frequency === 'MONTHLY' && rule.byDay.length === 1) {
      const [day] = rule.byDay;
      if (day?.ordinal === undefined) return undefined;
      monthlyByDay = { ordinal: day.ordinal, weekday: day.weekday };
    } else {
      return undefined;
    }
  }

  let ends: RecurrenceEnds = NEVER;
  if (rule.count !== undefined) {
    ends = { kind: 'after', count: rule.count };
  } else if (rule.until !== undefined) {
    const date = untilDate(rule.until, timeZone);
    if (date === undefined) return undefined;
    ends = { kind: 'on', date };
  }

  return {
    frequency: rule.frequency,
    interval: rule.interval,
    byDay,
    monthlyByDay,
    ends,
  };
}

/** The positional weekday Google's monthly preset uses: 1st–4th, else last. */
export function monthlyOrdinalFor(start: Date): {
  ordinal: number;
  weekday: WeekdayCode;
} {
  const nth = Math.ceil(start.getDate() / 7);
  return {
    ordinal: nth === 5 ? -1 : nth,
    weekday: WEEKDAY_CODES[start.getDay()] as WeekdayCode,
  };
}

/** One entry in the recurrence preset dropdown. */
export interface RecurrencePreset {
  id: string;
  label: string;
  config: RecurrenceConfig;
}

/**
 * Google Calendar's preset list, phrased from the event's start date as event
 * details phrase a rule.
 */
export function recurrencePresetsFor(start: Date): RecurrencePreset[] {
  const weekday = WEEKDAY_CODES[start.getDay()] as WeekdayCode;
  const preset = (id: string, config: RecurrenceConfig): RecurrencePreset => {
    const lines = buildRecurrenceLines(config, false);
    const label = formatRecurrenceDescription(lines, { start });
    return { id, label: label ?? '', config };
  };
  return [
    preset('daily', {
      frequency: 'DAILY',
      interval: 1,
      byDay: [],
      ends: NEVER,
    }),
    preset('weekly', {
      frequency: 'WEEKLY',
      interval: 1,
      byDay: [weekday],
      ends: NEVER,
    }),
    preset('monthly', {
      frequency: 'MONTHLY',
      interval: 1,
      byDay: [],
      monthlyByDay: monthlyOrdinalFor(start),
      ends: NEVER,
    }),
    preset('annually', {
      frequency: 'YEARLY',
      interval: 1,
      byDay: [],
      ends: NEVER,
    }),
    preset('weekdays', {
      frequency: 'WEEKLY',
      interval: 1,
      byDay: [...WORKWEEK],
      ends: NEVER,
    }),
  ];
}

/** Whether two configs produce the same rule. */
export function recurrenceConfigsEqual(
  first: RecurrenceConfig,
  second: RecurrenceConfig
): boolean {
  return (
    buildRecurrenceLines(first, false).join('\n') ===
    buildRecurrenceLines(second, false).join('\n')
  );
}

/** A sensible starting point for the custom editor. */
export function defaultCustomConfig(start: Date): RecurrenceConfig {
  return {
    frequency: 'WEEKLY',
    interval: 1,
    byDay: [WEEKDAY_CODES[start.getDay()] as WeekdayCode],
    ends: NEVER,
  };
}

/**
 * Where an edited event's rule counts its days while the form shows its
 * times in the reader's zone: the event's own zone, and how many days the
 * reader's calendar runs ahead of it at the event's time, null when that
 * differs on some day of the year.
 */
export interface RecurrenceZone {
  timeZone: string;
  shift: number | null;
  /** The occurrence's original start, which the shift is read at. */
  slot: string;
}

/**
 * Whether the form keeps `config` in the event zone's days: every rule when
 * the shift varies over the year, and a monthly "nth weekday", which no
 * shift says exactly (the day after the third Thursday is sometimes the
 * fourth Friday).
 */
function recurrenceInEventDays(
  config: RecurrenceConfig,
  zone: RecurrenceZone
): boolean {
  return (
    zone.shift === null ||
    (config.frequency === 'MONTHLY' && config.monthlyByDay !== undefined)
  );
}

function configShiftedBy(
  config: RecurrenceConfig,
  zone: RecurrenceZone | undefined,
  direction: 1 | -1
): RecurrenceConfig {
  if (
    !zone?.shift ||
    config.frequency !== 'WEEKLY' ||
    recurrenceInEventDays(config, zone)
  ) {
    return config;
  }
  const shift = zone.shift * direction;
  return {
    ...config,
    byDay: config.byDay.map(
      (day) =>
        WEEKDAY_CODES[
          (((WEEKDAY_CODES.indexOf(day) + shift) % 7) + 7) % 7
        ] as WeekdayCode
    ),
  };
}

/** A stored rule's config as the form shows it, in the reader's days. */
export function recurrenceConfigForForm(
  config: RecurrenceConfig,
  zone: RecurrenceZone | undefined
): RecurrenceConfig {
  return configShiftedBy(config, zone, 1);
}

/** The form's config as it is stored, back in the event zone's days. */
export function recurrenceConfigToStore(
  config: RecurrenceConfig,
  zone: RecurrenceZone | undefined
): RecurrenceConfig {
  return configShiftedBy(config, zone, -1);
}

/**
 * How the form words `config`: from `start`, the reader's, or for a config
 * kept in the event zone's days from `eventStart`, with that zone named.
 */
export function describeRecurrenceConfig(
  config: RecurrenceConfig,
  options: {
    allDay: boolean;
    start: Date;
    eventStart: Date;
    zone: RecurrenceZone | undefined;
    zoneName: string;
  }
): string | undefined {
  const inEventDays =
    options.zone !== undefined && recurrenceInEventDays(config, options.zone);
  const rule = formatRecurrenceDescription(
    buildRecurrenceLines(config, options.allDay),
    { start: inEventDays ? options.eventStart : options.start }
  );
  return rule && inEventDays
    ? t('calendar.recurrenceInZone', { rule, zone: options.zoneName })
    : rule;
}

/**
 * The preset list beside the reader's `start`: presets that shift exactly
 * are worded in the reader's days, the rest in the event zone's, from
 * `eventStart`, with that zone named.
 */
export function recurrencePresetsInZone(
  start: Date,
  eventStart: Date,
  zone: RecurrenceZone | undefined,
  zoneName: string
): RecurrencePreset[] {
  const presets = recurrencePresetsFor(start);
  if (!zone) return presets;
  const eventPresets = recurrencePresetsFor(eventStart);
  return presets.map((preset, index) => {
    const own = eventPresets[index];
    if (!own || !recurrenceInEventDays(preset.config, zone)) return preset;
    return {
      ...own,
      label:
        describeRecurrenceConfig(own.config, {
          allDay: false,
          start,
          eventStart,
          zone,
          zoneName,
        }) ?? own.label,
    };
  });
}

type RecurringEvent = Pick<
  CalendarEvent,
  'recurrenceLines' | 'recurrenceId' | 'occurrenceKey' | 'allDay' | 'timeZone'
>;

const DAY_MS = 86_400_000;

const zoneClockFormatters = new Map<string, Intl.DateTimeFormat | null>();

/**
 * Reads wall clocks in `timeZone`; undefined for a zone this browser doesn't
 * know, whose `Intl` formatter would throw.
 */
function zoneClockFormatter(timeZone: string) {
  let formatter = zoneClockFormatters.get(timeZone);
  if (formatter === undefined) {
    try {
      formatter = new Intl.DateTimeFormat('en-US', {
        timeZone,
        year: 'numeric',
        month: 'numeric',
        day: 'numeric',
        hour: 'numeric',
        minute: 'numeric',
        second: 'numeric',
        hourCycle: 'h23',
      });
    } catch {
      formatter = null;
    }
    zoneClockFormatters.set(timeZone, formatter);
  }
  return formatter ?? undefined;
}

/** The wall clock at `at` in `formatter`'s zone, read as if it were UTC. */
function wallClock(formatter: Intl.DateTimeFormat, at: number) {
  const parts = formatter.formatToParts(at);
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    Number(parts.find((candidate) => candidate.type === type)?.value);
  return Date.UTC(
    part('year'),
    part('month') - 1,
    part('day'),
    part('hour'),
    part('minute'),
    part('second')
  );
}

/** The zone's offset from UTC at `at`, in milliseconds. */
function zoneOffset(formatter: Intl.DateTimeFormat, at: number) {
  const whole = at - (at % 1000);
  return wallClock(formatter, whole) - whole;
}

/** Whether `timeZone`'s clock reads the same as the reader's at `at`. */
export function zoneReadsReaderClock(timeZone: string, at: Date) {
  const formatter = zoneClockFormatter(timeZone);
  if (!formatter || Number.isNaN(at.getTime())) return false;
  return (
    zoneOffset(formatter, at.getTime()) === -at.getTimezoneOffset() * 60_000
  );
}

const readerDayShifts = new Map<string, number | null>();

/**
 * How many calendar days later the reader's clock reads a series whose
 * occurrences start at `slot`'s wall time in the event's zone, or undefined
 * when that differs on some day of the slot's year: New York and London
 * change their clocks on different dates, so a 19:30 New York start is the
 * next day in London for most of the year and the same day for a few weeks.
 * The reader's clock is the device's unless `readerZone` names another.
 */
function readerDayShift(
  event: Intl.DateTimeFormat,
  timeZone: string,
  slot: Date,
  readerZone?: string
) {
  const wall = wallClock(event, slot.getTime());
  const start = ((wall % DAY_MS) + DAY_MS) % DAY_MS;
  const year = new Date(wall).getUTCFullYear();
  const deviceZone = new Intl.DateTimeFormat().resolvedOptions().timeZone;
  const zone = readerZone ?? deviceZone;
  const key = [timeZone, zone, year, start].join('|');
  if (!readerDayShifts.has(key)) {
    const reader = zone === deviceZone ? undefined : zoneClockFormatter(zone);
    readerDayShifts.set(
      key,
      reader === undefined && zone !== deviceZone
        ? null
        : yearlyDayShift(event, reader, slot, year, start)
    );
  }
  return readerDayShifts.get(key) ?? undefined;
}

function yearlyDayShift(
  event: Intl.DateTimeFormat,
  reader: Intl.DateTimeFormat | undefined,
  slot: Date,
  year: number,
  start: number
) {
  let offset = zoneOffset(event, slot.getTime());
  let shift: number | undefined;
  for (
    let day = Date.UTC(year, 0, 1);
    day < Date.UTC(year + 1, 0, 1);
    day += DAY_MS
  ) {
    let at = day + start - offset;
    const actual = zoneOffset(event, at);
    if (actual !== offset) {
      offset = actual;
      at = day + start - offset;
    }
    const readerDay = reader
      ? Math.floor(wallClock(reader, at) / DAY_MS) * DAY_MS
      : localDay(at);
    const dayShift = (readerDay - day) / DAY_MS;
    if (shift === undefined) shift = dayShift;
    else if (dayShift !== shift) return null;
  }
  return shift ?? null;
}

/** The device's calendar day at `at`, as a UTC midnight. */
function localDay(at: number) {
  const local = new Date(at);
  return Date.UTC(local.getFullYear(), local.getMonth(), local.getDate());
}

const WEEKDAY_ORDER = [
  'MO',
  'TU',
  'WE',
  'TH',
  'FR',
  'SA',
  'SU',
] as const satisfies readonly ParsedWeekdayCode[];

function shiftedWeekday(weekday: ParsedWeekdayCode, shift: number) {
  const index = (((WEEKDAYS[weekday].day - 1 + shift) % 7) + 7) % 7;
  return WEEKDAY_ORDER[index] ?? weekday;
}

/**
 * The rule as it reads `shift` days later or earlier, where the reader's
 * calendar day differs from the event's own; undefined when no rule says it
 * exactly ("the third Tuesday" a day later is not always a Wednesday of the
 * same rank, and a month's last day a day later is in the next month).
 */
function ruleShiftedBy(
  rule: ParsedRecurrenceRule,
  shift: number
): ParsedRecurrenceRule | undefined {
  if (shift === 0) return rule;
  if (rule.byDay.some((day) => day.ordinal !== undefined)) return undefined;
  // Months bound the days a rule names, so a rule with months shifts only
  // with month days that stay inside the month.
  if (rule.byMonth.length > 0 && rule.byMonthDay.length === 0) {
    return undefined;
  }
  // Every month has days 1 to 28: a day past them, or moved out of them,
  // is not in every month the rule covers.
  if (
    rule.byMonthDay.some(
      (day) => day < 1 || day > 28 || day + shift < 1 || day + shift > 28
    )
  ) {
    return undefined;
  }
  return {
    ...rule,
    byDay: rule.byDay.map(({ weekday }) => ({
      weekday: shiftedWeekday(weekday, shift),
    })),
    byMonthDay: rule.byMonthDay.map((day) => day + shift),
  };
}

function timeZoneName(timeZone: string, at: Date, locale: string) {
  const part = new Intl.DateTimeFormat(locale, {
    timeZone,
    timeZoneName: 'longGeneric',
  })
    .formatToParts(at)
    .find((part) => part.type === 'timeZoneName');
  return part?.value ?? timeZone;
}

/**
 * An event's rule worded in the reader's time zone, beside dates in that
 * zone: a Thursday 11 pm absence in New York repeats on Fridays for a reader
 * in London. A rule no wording says exactly there keeps the event's zone and
 * names it.
 */
function describeEventRecurrence(
  event: RecurringEvent,
  locales: DescriptionLocales
) {
  const parsed = parseRecurrenceLines(event.recurrenceLines);
  if (event.allDay) {
    return describeRecurrence(parsed, parseISO(event.occurrenceKey), locales);
  }
  // The occurrence key is the slot's original start, which a moved
  // occurrence keeps.
  const slot = new Date(event.occurrenceKey);
  if (!event.timeZone || !parsed.rule || Number.isNaN(slot.getTime())) {
    return describeRecurrence(parsed, slot, locales);
  }
  const clock = zoneClockFormatter(event.timeZone);
  if (!clock) return describeRecurrence(parsed, slot, locales);
  const shift = readerDayShift(clock, event.timeZone, slot);
  const rule =
    shift === undefined || !Number.isFinite(shift)
      ? undefined
      : ruleShiftedBy(parsed.rule, shift);
  if (rule) return describeRecurrence({ ...parsed, rule }, slot, locales);
  // The rule keeps the event's days: a weekly rule without weekdays repeats
  // on the start's weekday there.
  const ownRule =
    parsed.rule.frequency === 'WEEKLY' && parsed.rule.byDay.length === 0
      ? {
          ...parsed.rule,
          byDay: [
            {
              weekday: WEEKDAY_CODES[
                new Date(wallClock(clock, slot.getTime())).getUTCDay()
              ] as WeekdayCode,
            },
          ],
        }
      : parsed.rule;
  return describeRecurrence(
    { ...parsed, rule: ownRule },
    undefined,
    locales,
    timeZoneName(event.timeZone, slot, locales.words)
  );
}

/**
 * The zone an event's rule counts its days in, with the day shift event
 * details word the rule with for a reader whose clock is in `readerZone`
 * (the device's when omitted); undefined when the rule reads the same there
 * (all-day, no zone, or the same day).
 */
export function eventRecurrenceZone(
  event: Pick<RecurringEvent, 'allDay' | 'timeZone' | 'occurrenceKey'>,
  readerZone?: string
): RecurrenceZone | undefined {
  if (event.allDay || !event.timeZone) return undefined;
  const slot = new Date(event.occurrenceKey);
  const clock = zoneClockFormatter(event.timeZone);
  if (!clock || Number.isNaN(slot.getTime())) return undefined;
  const shift = readerDayShift(clock, event.timeZone, slot, readerZone);
  if (shift === 0) return undefined;
  return {
    timeZone: event.timeZone,
    shift: shift ?? null,
    slot: event.occurrenceKey,
  };
}

/** Stored rule lines worded as event details word them in `zone`. */
export function describeRecurrenceLinesInZone(
  recurrenceLines: string[],
  zone: RecurrenceZone
): string | undefined {
  return describeEventRecurrence(
    {
      recurrenceLines,
      occurrenceKey: zone.slot,
      allDay: false,
      timeZone: zone.timeZone,
    },
    interfaceLocales()
  );
}

/** The zone's name as event details name it beside a rule. */
export function recurrenceZoneName(timeZone: string, at: Date): string {
  return timeZoneName(timeZone, at, interfaceLocales().words);
}

function eventDescriptionOrFallback(
  event: RecurringEvent,
  description: string | undefined
) {
  if (description) return description;
  return event.recurrenceLines.length > 0 || event.recurrenceId !== undefined
    ? t('calendar.recurrenceRecurring')
    : undefined;
}

/**
 * How an event repeats, in the interface language and the reader's time
 * zone; undefined for a one-off event.
 */
export function eventRecurrenceDescription(
  event: RecurringEvent
): string | undefined {
  return eventDescriptionOrFallback(
    event,
    describeEventRecurrence(event, interfaceLocales())
  );
}

/** The same description in English, for event details and forwarded invitations. */
export function eventRecurrenceDescriptionInEnglish(
  event: RecurringEvent
): string | undefined {
  return inEnglish(() =>
    eventDescriptionOrFallback(
      event,
      describeEventRecurrence(event, ENGLISH_LOCALES)
    )
  );
}
