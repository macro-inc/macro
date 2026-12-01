import { formatLocale } from '@app/lib/i18n';
import { Result } from 'neverthrow';
import type { NumberFormat } from '../view';

/** Axis numbers at or past this shorten to 25K. */
const COMPACT_FROM = 10_000;

type FormatOptions = {
  /** Shorten large numbers: 12.9K, $4.2M. */
  compact?: boolean;
  /** Write a + before a positive number, for a change. */
  signed?: boolean;
};

function decimals(format: NumberFormat | null | undefined): number | undefined {
  const digits = format?.decimals;
  if (digits === null || digits === undefined) return undefined;
  return Math.min(4, Math.max(0, Math.round(digits)));
}

function intlOptions(
  format: NumberFormat | null | undefined,
  options: FormatOptions
): Intl.NumberFormatOptions {
  const digits = decimals(format);
  const style = format?.style ?? 'number';
  const base: Intl.NumberFormatOptions = {
    ...(options.compact ? { notation: 'compact' } : {}),
    ...(options.signed ? { signDisplay: 'exceptZero' } : {}),
  };
  if (style === 'currency') {
    return {
      ...base,
      style: 'currency',
      currency: format?.currency || 'USD',
      ...(digits !== undefined
        ? { minimumFractionDigits: digits, maximumFractionDigits: digits }
        : options.compact
          ? { maximumFractionDigits: 1 }
          : {}),
    };
  }
  if (style === 'percent') {
    return {
      ...base,
      style: 'percent',
      maximumFractionDigits: digits ?? 1,
      ...(digits !== undefined ? { minimumFractionDigits: digits } : {}),
    };
  }
  return {
    ...base,
    maximumFractionDigits: digits ?? (options.compact ? 1 : 2),
    ...(digits !== undefined ? { minimumFractionDigits: digits } : {}),
  };
}

/** The browser's formatter; an unknown currency code throws building it. */
const formatter = Result.fromThrowable(
  (format: NumberFormat | null | undefined, options: FormatOptions) =>
    new Intl.NumberFormat(formatLocale(), intlOptions(format, options)),
  () => ({ kind: 'unknown-currency' as const })
);

/**
 * A number as its format says it reads, in the interface locale: `$1,284`,
 * `25%` for 0.25, `12 hrs`. A currency code the browser does not know reads
 * as a plain number with the code after it.
 */
export function formatNumber(
  value: number,
  format?: NumberFormat | null,
  options: FormatOptions = {}
): string {
  const text = formatter(format, options).match(
    (intl) => intl.format(value),
    // A currency code the browser does not know: the number, then the code.
    () =>
      `${new Intl.NumberFormat(formatLocale(), intlOptions(undefined, options)).format(value)} ${format?.currency ?? ''}`.trim()
  );
  const unit = format?.unit?.trim();
  return unit ? `${text} ${unit}` : text;
}

/** A cell or value that may already be text, or missing. */
export function formatValue(
  value: number | string | null | undefined,
  format?: NumberFormat | null
): string {
  if (value === null || value === undefined) return '—';
  return typeof value === 'number' ? formatNumber(value, format) : value;
}

/**
 * The formatter an axis uses for its ticks: values in full, shortened when
 * the largest reaches ten thousand, one style per axis.
 */
export function axisFormatter(
  values: readonly (number | null)[],
  format?: NumberFormat | null
): (value: number) => string {
  const largest = Math.max(0, ...values.map((value) => Math.abs(value ?? 0)));
  const compact = largest >= COMPACT_FROM;
  // Ticks are round numbers: the format's fixed digits, or money's cents,
  // would only pad them.
  const ticks = format ? { style: format.style, ...unitOf(format) } : undefined;
  const whole = format?.style === 'currency' && largest >= 10;
  const tickFormat: NumberFormat | undefined =
    ticks && whole ? { ...ticks, decimals: 0 } : ticks;
  return (value) => formatNumber(value, tickFormat, { compact });
}

/** A format's currency and unit, without its digits. */
function unitOf(format: NumberFormat): Pick<NumberFormat, 'currency' | 'unit'> {
  return {
    ...(format.currency ? { currency: format.currency } : {}),
    ...(format.unit ? { unit: format.unit } : {}),
  };
}
