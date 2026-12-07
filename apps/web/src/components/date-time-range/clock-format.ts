export type ClockFormat = '12-hour' | '24-hour';

/** Calendar clocks use compact markers; native hour12 controls keep Intl labels. */
export type ClockDisplayFormat = ClockFormat | boolean;

export interface ClockTimeOptions {
  /** Drops `:00` from a time on the hour, and the space before AM/PM. */
  compact?: boolean;
  showDayPeriod?: boolean;
  /** The locale the clock is written for; the browser's when unset. */
  locale?: string;
}

export interface ClockRangeOptions {
  separator?: string;
  locale?: string;
}

export const CLOCK_FORMAT_OPTIONS = {
  '12-hour': { hour: 'numeric', minute: '2-digit', hour12: true },
  '24-hour': { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' },
} satisfies Record<ClockFormat, Intl.DateTimeFormatOptions>;

const HOUR_ONLY_12_HOUR_OPTIONS: Intl.DateTimeFormatOptions = {
  hour: 'numeric',
  hour12: true,
};
const NATIVE_CLOCK_OPTIONS = {
  true: { hour: 'numeric', minute: '2-digit', hour12: true },
  false: { hour: 'numeric', minute: '2-digit', hour12: false },
} satisfies Record<'true' | 'false', Intl.DateTimeFormatOptions>;
const LOCALE_CLOCK_OPTIONS: Intl.DateTimeFormatOptions = {
  hour: 'numeric',
  minute: '2-digit',
};

/**
 * AM/PM as English writes it (German, French and others borrow it), which a
 * clock lowercases and closes up (`3:15pm`). A language's own marker keeps its
 * case and spacing (`3:15 p. m.`, `오후 3:15`).
 */
const PLAIN_DAY_PERIOD = /^[ap]m$/i;

const FORMATTERS = new Map<
  Intl.DateTimeFormatOptions,
  Map<string, Intl.DateTimeFormat>
>();

function clockFormatter(
  options: Intl.DateTimeFormatOptions,
  locale: string | undefined
): Intl.DateTimeFormat {
  let byLocale = FORMATTERS.get(options);
  if (!byLocale) {
    byLocale = new Map();
    FORMATTERS.set(options, byLocale);
  }
  const key = locale ?? '';
  let formatter = byLocale.get(key);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat(locale, options);
    byLocale.set(key, formatter);
  }
  return formatter;
}

/** Formats a clock preference without changing the underlying local time. */
export function formatClockTime(
  date: Date,
  format?: ClockDisplayFormat,
  options: ClockTimeOptions = {}
): string {
  const { compact = false, showDayPeriod = true, locale } = options;
  if (format === undefined)
    return clockFormatter(LOCALE_CLOCK_OPTIONS, locale).format(date);
  if (typeof format === 'boolean')
    return clockFormatter(
      NATIVE_CLOCK_OPTIONS[format ? 'true' : 'false'],
      locale
    ).format(date);
  if (format === '24-hour')
    return clockFormatter(CLOCK_FORMAT_OPTIONS['24-hour'], locale).format(date);

  const { parts, plain, hideMinutes } = twelveHourParts(date, compact, locale);
  // Next to a day period that is hidden or closed up, the space toward it goes.
  const closeUp = !showDayPeriod || plain;
  return parts
    .map((part, index) => {
      if (part.type === 'dayPeriod') {
        if (!showDayPeriod) return '';
        return plain ? part.value.toLocaleLowerCase(locale) : part.value;
      }
      if (part.type === 'minute') return hideMinutes ? '' : part.value;
      if (part.type !== 'literal') return part.value;
      const next = parts[index + 1];
      if (hideMinutes && next?.type === 'minute') return '';
      let value = part.value;
      if (closeUp && next?.type === 'dayPeriod') value = value.trimEnd();
      if (closeUp && parts[index - 1]?.type === 'dayPeriod')
        value = value.trimStart();
      return value;
    })
    .join('');
}

/**
 * A 12-hour clock's parts. A compact time on the hour drops `:00` where AM/PM
 * is plain (`3pm`), since German's own hour reads `3 Uhr PM`, and otherwise
 * reads as the language writes an hour (`午後3時`, `3 p. m.`).
 */
function twelveHourParts(
  date: Date,
  compact: boolean,
  locale: string | undefined
) {
  const withMinutes = clockFormatter(
    CLOCK_FORMAT_OPTIONS['12-hour'],
    locale
  ).formatToParts(date);
  const plain = withMinutes.some(
    (part) => part.type === 'dayPeriod' && PLAIN_DAY_PERIOD.test(part.value)
  );
  const onTheHour = compact && date.getMinutes() === 0;
  return {
    parts:
      onTheHour && !plain
        ? clockFormatter(HOUR_ONLY_12_HOUR_OPTIONS, locale).formatToParts(date)
        : withMinutes,
    plain,
    hideMinutes: onTheHour && plain,
  };
}

/** The day period a compact clock names for `date`. */
function dayPeriodOf(date: Date, locale: string | undefined) {
  return twelveHourParts(date, true, locale).parts.find(
    (part) => part.type === 'dayPeriod'
  )?.value;
}

function dayPeriodLeads(locale: string | undefined) {
  const { parts } = twelveHourParts(new Date(2000, 0, 1, 15), true, locale);
  const period = parts.findIndex((part) => part.type === 'dayPeriod');
  return (
    period !== -1 && period < parts.findIndex((part) => part.type === 'hour')
  );
}

/**
 * A compact clock range that names a day period both ends share once, where
 * the language puts it: after the end in English (`2 – 4pm`), before the
 * start in Japanese (`午後2時 – 4時`).
 */
export function formatClockRange(
  start: Date,
  end: Date,
  format: ClockFormat,
  options: ClockRangeOptions = {}
) {
  const { separator = ' – ', locale } = options;
  const shared =
    format === '12-hour' &&
    dayPeriodOf(start, locale) === dayPeriodOf(end, locale);
  const leads = shared && dayPeriodLeads(locale);
  const from = formatClockTime(start, format, {
    compact: true,
    showDayPeriod: !shared || leads,
    locale,
  });
  const to = formatClockTime(end, format, {
    compact: true,
    showDayPeriod: !shared || !leads,
    locale,
  });
  return `${from}${separator}${to}`;
}
