import {
  formatAnswerDate,
  formatAnswerDayInYear,
} from '@app/features/database-query/core/answer-format';
import { formatQueryValue } from '@app/features/database-query/core/query';
import type {
  QueryChartData,
  QueryChartPoint,
} from '@app/features/database-query/core/query-chart';
import { t } from '@app/lib/i18n';
import type { WidgetOf } from '../view';
import { calendarDay, monthLabels } from './dates';
import { axisFormatter, formatNumber } from './format';

function allDays(days: (Date | undefined)[]): days is Date[] {
  return days.every((day) => day !== undefined);
}

type DatedLabels = {
  days: Date[];
  /** Indexes into the labels, in calendar order. */
  order: number[];
  /** What the axis prints for each day, in calendar order. */
  labels: string[];
};

/**
 * Labels that are all calendar days, in calendar order with the text the axis
 * prints for each. Days far apart can print alike (years 0 and 1 both print
 * as 1), and such labels stay as written.
 */
function datedLabels(labels: readonly string[]): DatedLabels | undefined {
  const days = labels.map(calendarDay);
  if (!allDays(days)) return undefined;
  const order = labels
    .map((_, index) => index)
    .sort((a, b) => days[a].getTime() - days[b].getTime());
  const oneYear = new Set(days.map((day) => day.getFullYear())).size === 1;
  const printed = order.map((index) =>
    oneYear ? formatAnswerDayInYear(days[index]) : formatAnswerDate(days[index])
  );
  if (new Set(printed).size !== printed.length) return undefined;
  return { days, order, labels: printed };
}

/**
 * A chart widget as the saved-query chart draws it. The server has checked
 * that every series has one value per distinct label; labels that are all
 * calendar days read as dates in calendar order, on a time axis when the
 * chart is a line or an area. A donut is a pie's data: one series, one
 * slice per label.
 */
export function chartData(
  chart: WidgetOf<'chart'>,
  /** Draw it as generative UI does: months read as months. */
  generative = false
): QueryChartData {
  // Months read as months ("Dec 2025", "Jan 2026") on a category axis, the
  // same at every width; other calendar days read as dates.
  const months = generative ? monthLabels(chart.labels) : undefined;
  const dated = months ? undefined : datedLabels(chart.labels);
  // Indexes into the labels and values, in the order the axis reads them.
  const order =
    months?.order ?? dated?.order ?? chart.labels.map((_, index) => index);
  const labels = months?.labels ?? dated?.labels ?? chart.labels;
  const timeAxis = (chart.kind === 'line' || chart.kind === 'area') && !!dated;
  const numberFormat = chart.format ?? undefined;
  const tipValue = (value: number | null) =>
    value !== null && numberFormat
      ? formatNumber(value, numberFormat)
      : formatQueryValue(value);
  const points = chart.series.flatMap((series) =>
    order.map((index, position): QueryChartPoint => {
      const value = series.values[index];
      return {
        x: timeAxis && dated ? dated.days[index] : labels[position],
        label: labels[position],
        series: series.name,
        value,
        tip: `${labels[position]}\n${series.name}: ${tipValue(value)}`,
      };
    })
  );
  const mark = chart.kind === 'donut' ? 'pie' : chart.kind;
  return {
    mark,
    config: {
      x: '',
      y: chart.series.map((series) => series.name),
      title: chart.title,
    },
    stack:
      (chart.kind === 'bar' || chart.kind === 'area') &&
      !!chart.stacked &&
      chart.series.length > 1,
    title: chart.title,
    scale: dated ? 'date' : 'category',
    categories: labels,
    series: chart.series.map((series) => series.name),
    points,
    omitted: 0,
    ...generativeOptions(chart),
  };
}

/** What the generative chart adds: its bars' direction, number format and goal. */
function generativeOptions(
  chart: WidgetOf<'chart'>
): Pick<QueryChartData, 'orientation' | 'formatValue' | 'goal'> {
  const numberFormat = chart.format ?? undefined;
  const values = chart.series.flatMap((series) => series.values);
  const goal = chart.goal ?? undefined;
  const drawnGoal = chart.kind === 'donut' ? undefined : goal;
  const axis = numberFormat
    ? axisFormatter([...values, goal ?? null], numberFormat)
    : undefined;
  const horizontal = chart.horizontal ?? undefined;
  return {
    ...(chart.kind === 'bar' && horizontal !== undefined
      ? { orientation: horizontal ? 'rows' : 'columns' }
      : {}),
    ...(axis ? { formatValue: axis } : {}),
    ...(drawnGoal !== undefined
      ? {
          goal: {
            value: drawnGoal,
            label: t('generativeUi.goal', {
              value: axis ? axis(drawnGoal) : formatQueryValue(drawnGoal),
            }),
          },
        }
      : {}),
  };
}
