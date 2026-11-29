import {
  formatAnswerDate,
  formatAnswerDayInYear,
} from '@app/features/database-query/core/answer-format';
import { formatQueryValue } from '@app/features/database-query/core/query';
import type {
  QueryChartData,
  QueryChartPoint,
} from '@app/features/database-query/core/query-chart';
import { format, isValid, parseISO } from 'date-fns';
import type { WidgetOf } from '../view';

/** A calendar day as the agent writes one: "2026-11-20". */
const CALENDAR_DAY = /^\d{4}-\d{2}-\d{2}$/;

/**
 * The day a label names, at local midnight, if it is a real calendar day here:
 * a day the time zone skipped parses as the next one, so it stays a label.
 */
function calendarDay(label: string): Date | undefined {
  if (!CALENDAR_DAY.test(label)) return undefined;
  const day = parseISO(label);
  return isValid(day) && format(day, 'uuuu-MM-dd') === label ? day : undefined;
}

function allDays(days: (Date | undefined)[]): days is Date[] {
  return days.every((day) => day !== undefined);
}

/**
 * A chart widget as the saved-query chart draws it. The server has checked
 * that every series has one value per distinct label; labels that are all
 * calendar days read as dates in calendar order, on a time axis when the
 * chart is a line.
 */
export function chartData(chart: WidgetOf<'chart'>): QueryChartData {
  const days = chart.labels.map(calendarDay);
  const dated = allDays(days) ? days : undefined;
  // Indexes into the labels and values, in the order the axis reads them.
  const order = chart.labels.map((_, index) => index);
  if (dated) order.sort((a, b) => dated[a].getTime() - dated[b].getTime());
  const oneYear =
    !!dated && new Set(dated.map((day) => day.getFullYear())).size === 1;
  const label = (index: number) => {
    if (!dated) return chart.labels[index];
    return oneYear
      ? formatAnswerDayInYear(dated[index])
      : formatAnswerDate(dated[index]);
  };
  const labels = order.map(label);
  const timeAxis = chart.kind === 'line' && !!dated;
  const points = chart.series.flatMap((series) =>
    order.map((index, position): QueryChartPoint => {
      const value = series.values[index];
      return {
        x: timeAxis && dated ? dated[index] : labels[position],
        label: labels[position],
        series: series.name,
        value,
        tip: `${labels[position]}\n${series.name}: ${formatQueryValue(value)}`,
      };
    })
  );
  return {
    mark: chart.kind,
    config: {
      x: '',
      y: chart.series.map((series) => series.name),
      title: chart.title,
    },
    stack: false,
    title: chart.title,
    scale: dated ? 'date' : 'category',
    categories: labels,
    series: chart.series.map((series) => series.name),
    points,
    omitted: 0,
  };
}
