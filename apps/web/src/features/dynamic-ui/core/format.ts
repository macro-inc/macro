import { formatLocale } from '@app/lib/i18n';
import { scaleLinear } from 'd3-scale';
import { Result } from 'neverthrow';
import type { NumberFormat } from '../view';

/** Axis numbers at or past this shorten to 25K. */
const COMPACT_FROM = 10_000;

type FormatOptions = {
  /** Shorten large numbers: 12.9K, $4.2M. */
  compact?: boolean;
  /** Write a + before a positive number, for a change. */
  signed?: boolean;
  /** At most this many digits after the point, whatever the format says. */
  fractionDigits?: number;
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
  const fixed = intlDigits(format, options);
  if (options.fractionDigits === undefined) return fixed;
  return {
    ...fixed,
    minimumFractionDigits: 0,
    maximumFractionDigits: options.fractionDigits,
  };
}

function intlDigits(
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

/** How many ticks a value axis may draw: few on a column chart, more on rows. */
const TICK_COUNTS = [5, 10];
/** Ticks never need more digits than this to tell apart. */
const MAX_TICK_DIGITS = 4;

/**
 * The formatter an axis uses for its ticks: shortened when the largest value
 * reaches ten thousand, one style per axis, with the fewest digits after the
 * point that still tell every tick apart ($1M, $1.2M, $1.4M; never $1M three
 * times).
 */
export function axisFormatter(
  values: readonly (number | null)[],
  format?: NumberFormat | null
): (value: number) => string {
  const finite = values.filter(
    (value): value is number => value !== null && Number.isFinite(value)
  );
  const low = Math.min(0, ...finite);
  const high = Math.max(0, ...finite);
  const compact = Math.max(Math.abs(low), Math.abs(high)) >= COMPACT_FROM;
  // The format's own digits would only pad round ticks.
  const ticks = format ? { style: format.style, ...unitOf(format) } : undefined;
  const sets = TICK_COUNTS.map((count) =>
    scaleLinear()
      .domain([low, high === low ? low + 1 : high])
      .nice(count)
      .ticks(count)
  );
  const at = (fractionDigits: number) => (value: number) =>
    formatNumber(value, ticks, { compact, fractionDigits });
  for (let digits = 0; digits < MAX_TICK_DIGITS; digits += 1) {
    const label = at(digits);
    if (sets.every((set) => new Set(set.map(label)).size === set.length))
      return label;
  }
  return at(MAX_TICK_DIGITS);
}

/** A format's currency and unit, without its digits. */
function unitOf(format: NumberFormat): Pick<NumberFormat, 'currency' | 'unit'> {
  return {
    ...(format.currency ? { currency: format.currency } : {}),
    ...(format.unit ? { unit: format.unit } : {}),
  };
}
