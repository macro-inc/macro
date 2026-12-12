import {
  dateTimeSeparator,
  formatClockTime,
} from '@app/components/date-time-range/clock-format';
import { formatLocale, t } from '@app/lib/i18n';
import { getPropertyOptionLabel } from '@entity/utils/task-properties';
import { NUMBER_DECIMAL_PLACES } from '../constants';
import type { DateRangeValue, Property, PropertyOptionValue } from '../types';
import { localeDateFormat } from './date-format';
import { clockIs12Hour } from './start-due';
import { systemOptionLabel } from './system-labels';

type PropertyValueUnion = string | number | Date | boolean;

const NUMBER_FORMAT = new Intl.NumberFormat('en-US', {
  maximumFractionDigits: NUMBER_DECIMAL_PLACES,
});

/**
 * Format a number with thousands separators and up to 4 decimal places
 * Uses exponential notation for numbers beyond safe integer range
 */
export function formatNumber(value: number): string {
  // Use exponential notation for numbers beyond 15 digits
  // 15 is the largest js can handle
  if (Math.abs(value) >= 1e15 || (value !== 0 && Math.abs(value) < 1e-15)) {
    return value.toExponential(NUMBER_DECIMAL_PLACES);
  }
  // Round to 4 decimal places and remove trailing zeros
  const rounded = parseFloat(value.toFixed(NUMBER_DECIMAL_PLACES));
  return NUMBER_FORMAT.format(rounded === 0 ? 0 : rounded);
}

/** The locale surfaces not translated yet keep their dates and values in. */
export const UNTRANSLATED_LOCALE = 'en-US';

const DAY_YEAR: Intl.DateTimeFormatOptions = {
  month: 'short',
  day: 'numeric',
  year: 'numeric',
};

const DAY_TIME: Intl.DateTimeFormatOptions = {
  month: 'short',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit',
};

// One formatter for every date: toLocaleDateString builds one per call,
// which a table of a thousand dates pays for a thousand times.
/**
 * Format a date value for display, in the interface language unless `locale`
 * names another
 */
export function formatDate(
  value: Date | string,
  locale: string = formatLocale()
): string {
  const date = typeof value === 'string' ? new Date(value) : value;
  return localeDateFormat('day-year', DAY_YEAR, locale).format(date);
}

/**
 * A date property's value: with its time of day when it has one and
 * `showTime` is on, compact as on a calendar event (`Nov 26, 2:30pm`, the
 * year added when it is not the current one), else the day alone.
 */
export function formatDateValue(
  value: Date,
  hasTime: boolean | undefined,
  showTime: boolean,
  now = new Date()
): string {
  if (!hasTime || !showTime) return formatDate(value);
  const day =
    value.getFullYear() === now.getFullYear()
      ? localeDateFormat('day', { month: 'short', day: 'numeric' }).format(
          value
        )
      : formatDate(value);
  const locale = formatLocale();
  const time = formatClockTime(value, clockIs12Hour() ? '12-hour' : '24-hour', {
    compact: true,
    locale,
  });
  return `${day}${dateTimeSeparator(locale)}${time}`;
}

/**
 * A time range, compact where its ends share a day, month or year: all day
 * `Oct 9 – 13, 2026`; timed `Oct 9, 9:00 AM – 5:00 PM` or
 * `Oct 9, 9:00 AM – Oct 13, 5:00 PM`, on the calendar's 12- or 24-hour clock.
 */
export function formatTimeRange(
  range: DateRangeValue,
  locale: string = formatLocale()
): string {
  if (range.allDay) {
    return localeDateFormat('day-year', DAY_YEAR, locale).formatRange(
      range.start,
      range.end
    );
  }
  const hour12 = clockIs12Hour();
  return localeDateFormat(
    `day-time-${hour12 ? 12 : 24}`,
    { ...DAY_TIME, hour12 },
    locale
  ).formatRange(range.start, range.end);
}

/**
 * Format a boolean value for display
 */
export function formatBoolean(value: boolean): string {
  return value ? t('taskProperties.valueTrue') : t('taskProperties.valueFalse');
}

/**
 * Extract domain from a URL for display
 */
export function extractDomain(url: string): string {
  try {
    const urlObj = new URL(url);
    return urlObj.hostname;
  } catch {
    return url;
  }
}

/**
 * Format a property value for display
 * Handles all value types including looking up select options by ID
 * Returns '—' for undefined/null values
 */
export const formatPropertyValue = (
  property: Property,
  value: PropertyValueUnion | string | null | undefined
): string => {
  // Handle undefined/null values
  if (value === undefined || value === null) {
    return '';
  }

  // For select types, value is an option ID - look it up in property.options
  if (
    property.valueType === 'SELECT_STRING' ||
    property.valueType === 'SELECT_NUMBER'
  ) {
    const optionId = typeof value === 'string' ? value : String(value);
    return formatOptionValueById(optionId, property.options);
  }

  if (property.valueType === 'DATE' && value instanceof Date) {
    return formatDate(value);
  }

  if (property.valueType === 'BOOLEAN' && typeof value === 'boolean') {
    return formatBoolean(value);
  }

  if (property.valueType === 'NUMBER' && typeof value === 'number') {
    return formatNumber(value);
  }

  let formattedValue = value.toString();

  // Filter out "macro|" prefix for system owner properties
  if (property.displayName === 'Owner') {
    formattedValue = formattedValue.replace('macro|', '');
  }

  return formattedValue;
};

/**
 * Format a property option value by looking up its UUID in the options list
 * Used when you have an option ID and need to display its value
 *
 * @param optionId - The UUID of the option
 * @param options - The property's options array (from property.options)
 * @returns Formatted display value or the ID if not found
 */
const formatOptionValueById = (
  optionId: string,
  options: Array<{ id: string; value: PropertyOptionValue }> | undefined
): string => {
  const option = options?.find((opt) => opt.id === optionId);
  if (option) return formatOptionValue(option);
  return (
    systemOptionLabel(optionId) ?? getPropertyOptionLabel(optionId) ?? optionId
  );
};

/**
 * Format a property option value for display (used when you already have the option object)
 * Takes a PropertyOption object and extracts its display value
 */
export const formatOptionValue = (option: {
  id?: string;
  source_option_id?: string | null;
  value: PropertyOptionValue;
}): string => {
  const optionValue = option.value;
  if ('type' in optionValue && 'value' in optionValue) {
    if (optionValue.type === 'string') {
      return (
        (option.id &&
          systemOptionLabel(
            option.source_option_id ?? option.id,
            optionValue.value
          )) ||
        optionValue.value
      );
    }
    if (optionValue.type === 'number') {
      return optionValue.value.toString();
    }
  }
  return t('taskProperties.noValue');
};

/**
 * Get the raw option value (for comparison/selection)
 * Takes a PropertyOption object and extracts its raw value
 */
const _getOptionValue = (option: { value: PropertyOptionValue }): string => {
  const optionValue = option.value;
  if ('type' in optionValue && 'value' in optionValue) {
    if (optionValue.type === 'string') {
      return optionValue.value;
    }
    if (optionValue.type === 'number') {
      return optionValue.value.toString();
    }
  }
  return '';
};
