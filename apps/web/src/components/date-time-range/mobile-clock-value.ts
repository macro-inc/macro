import type { ClockFormat } from './clock-format';
import { parseTimeValue, typedTimeCandidates } from './time-options';

/** Split display parts so a clock field can align its meridiem independently. */
export function mobileClockValue(
  value: string,
  format?: ClockFormat,
  locale?: string
) {
  const minutes = parseTimeValue(value);
  if (minutes === undefined) return { time: '', meridiem: '' };
  const date = new Date(2000, 0, 1, Math.floor(minutes / 60), minutes % 60);
  const options: Intl.DateTimeFormatOptions = {
    hour: 'numeric',
    minute: '2-digit',
  };
  if (format === '24-hour') {
    options.hour = '2-digit';
    options.hourCycle = 'h23';
  } else if (format === '12-hour') options.hour12 = true;
  const parts = new Intl.DateTimeFormat(locale, options).formatToParts(date);
  return {
    time: parts
      .filter((part) => part.type !== 'dayPeriod')
      .map((part) => part.value)
      .join('')
      .trim(),
    meridiem:
      parts
        .find((part) => part.type === 'dayPeriod')
        ?.value.toLocaleLowerCase(locale) ?? '',
  };
}

/** Keep the typed entry verbatim while showing a trailing meridiem hint only for bare 12-hour input. */
export function editableClockValue(
  value: string,
  text: string | undefined,
  matchedValue: string | undefined,
  format?: ClockFormat,
  locale?: string
) {
  if (text === undefined) {
    return mobileClockValue(matchedValue ?? value, format, locale);
  }

  const trimmed = text.trim();
  const hasLetters = /\p{L}/u.test(trimmed);
  const is24HourEntry =
    typedTimeCandidates(trimmed).length === 1 ||
    /^(?:0\d?|1[3-9]|2\d):/.test(trimmed);
  const meridiem =
    matchedValue && !hasLetters && !is24HourEntry
      ? mobileClockValue(matchedValue, format, locale).meridiem
      : '';

  return {
    time: text,
    meridiem,
  };
}
