import {
  formatAnswerDate,
  formatAnswerDayInYear,
} from '@app/features/database-query/core/answer-format';
import { formatQueryValue } from '@app/features/database-query/core/query';
import type {
  QueryChartData,
  QueryChartPoint,
} from '@app/features/database-query/core/query-chart';
import type { WidgetOf } from '../view';

/** A calendar day as the agent writes one: "2026-11-20". */
const CALENDAR_DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

/** The day a label names, at local midnight, if it is a real calendar day. */
function calendarDay(label: string): Date | undefined {
  const parts = CALENDAR_DAY.exec(label);
  if (!parts) return undefined;
  const [year, month, day] = parts.slice(1).map(Number);
  const date = new Date(year, month - 1, day);
  return date.getMonth() === month - 1 && date.getDate() === day
    ? date
    : undefined;
}

function allDays(days: (Date | undefined)[]): days is Date[] {
  return days.every((day) => day !== undefined);
}

/**
 * A chart widget as the saved-query chart draws it. The server has checked
 * that every series has one value per distinct label; labels that are all
 * calendar days read as dates, on a time axis when the chart is a line.
 */
export function chartData(chart: WidgetOf<'chart'>): QueryChartData {
  const days = chart.labels.map(calendarDay);
  const dated = allDays(days) ? days : undefined;
  const oneYear =
    !!dated && new Set(dated.map((day) => day.getFullYear())).size === 1;
  const labels = dated
    ? dated.map((day) =>
        oneYear ? formatAnswerDayInYear(day) : formatAnswerDate(day)
      )
    : chart.labels;
  const timeAxis = chart.kind === 'line' && !!dated;
  const points = chart.series.flatMap((series) =>
    series.values.map((value, index): QueryChartPoint => {
      const label = labels[index];
      return {
        x: timeAxis && dated ? dated[index] : label,
        label,
        series: series.name,
        value,
        tip: `${label}\n${series.name}: ${formatQueryValue(value)}`,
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
