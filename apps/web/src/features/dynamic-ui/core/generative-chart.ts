import { CHART_PALETTE } from '@app/features/database-query/core/chart-palette';
import type { QueryChartData } from '@app/features/database-query/core/query-chart';
import type { WidgetOf } from '../view';
import { chartData } from './chart';
import { axisFormatter, formatNumber } from './format';

/** Average width of an 11px label character, as the Plot chart measures. */
const CHARACTER_WIDTH = 6.5;
/** About what a column chart keeps for its value axis and right edge. */
const COLUMN_CHROME = 72;
/** More categories than this stay columns however long their names. */
const MAX_AUTO_ROWS = 15;
/** Most bars that print their values. */
const MAX_LABELLED_BARS = 8;
/** Bar labels shorten from here: $1.3M, not $1,318,400. */
const COMPACT_LABELS_FROM = 100_000;

/**
 * A chart's data as generative UI draws it at a width: bars run as rows when
 * the chart asks or when their names would not fit side by side under
 * columns, a few bars of one series print their values, and the value axis
 * always reads with distinct ticks.
 */
export function generativeChartData(
  chart: WidgetOf<'chart'>,
  width: number
): QueryChartData {
  const data = chartData(chart, true);
  const values = chart.series.flatMap((series) => series.values);
  const format = chart.format ?? undefined;
  const largest = Math.max(0, ...values.map((value) => Math.abs(value ?? 0)));
  const single = chart.series.length === 1 && !data.stack;
  return {
    ...data,
    formatValue:
      data.formatValue ?? axisFormatter([...values, chart.goal ?? null]),
    orientation: orientation(chart, data, width),
    thinDates: true,
    wrapLabels: true,
    ...(chart.kind === 'bar' &&
    single &&
    data.categories.length <= MAX_LABELLED_BARS
      ? {
          barLabel: (value: number) =>
            formatNumber(value, format, {
              compact: largest >= COMPACT_LABELS_FROM,
            }),
        }
      : {}),
  };
}

function orientation(
  chart: WidgetOf<'chart'>,
  data: QueryChartData,
  width: number
): 'rows' | 'columns' {
  if (chart.horizontal !== undefined && chart.horizontal !== null)
    return chart.horizontal ? 'rows' : 'columns';
  if (data.scale !== 'category' || data.categories.length > MAX_AUTO_ROWS)
    return 'columns';
  const longest = Math.max(0, ...data.categories.map((label) => label.length));
  const room = (width - COLUMN_CHROME) / data.categories.length;
  // Names that would have to turn to fit read better beside their bars.
  return longest * CHARACTER_WIDTH + 8 > room ? 'rows' : 'columns';
}

/** A series that is the yardstick for another: a budget, last period, a plan. */
const REFERENCE =
  /\b(budget|target|plan(ned)?|goal|forecast|baseline|benchmark|last|previous|prior|prev)\b/i;
/** The yardstick's colour: quieter than the data it measures. */
const MUTED = 'var(--color-ink-disabled)';

/**
 * Series colors in series order. Two series where one is the other's
 * yardstick (Budget vs Actual, Last week vs This week) draw the yardstick
 * muted and the other in the palette's first colour; otherwise the palette.
 */
export function seriesPalette(series: readonly string[]): readonly string[] {
  if (series.length !== 2) return CHART_PALETTE;
  const reference = series.map((name) => REFERENCE.test(name));
  if (reference[0] === reference[1]) return CHART_PALETTE;
  return reference.map((muted) => (muted ? MUTED : CHART_PALETTE[0]));
}
