import { t } from '@app/lib/i18n';
import type {
  AreaYOptions,
  BarXOptions,
  BarYOptions,
  DotOptions,
  LineYOptions,
  PlotOptions,
  RuleXOptions,
  RuleYOptions,
  ScaleOptions,
  TextOptions,
  TipOptions,
} from '@observablehq/plot';
import { differenceInCalendarDays, eachDayOfInterval } from 'date-fns';
import { match } from 'ts-pattern';
import {
  formatAnswerDate,
  formatAnswerDayInYear,
  formatAnswerNumber,
} from './answer-format';
import { formatQueryValue } from './query';
import type { QueryChartData, QueryChartPoint } from './query-chart';

type Points = readonly QueryChartPoint[];
/**
 * Plot marks by name, so the whole chart stays plain data until the
 * renderer has loaded Plot and builds each one.
 */
export type PlotMark =
  | { mark: 'barX'; data: Points; options: BarXOptions }
  | { mark: 'barY'; data: Points; options: BarYOptions }
  | { mark: 'lineY'; data: Points; options: LineYOptions }
  | { mark: 'areaY'; data: Points; options: AreaYOptions }
  | { mark: 'dot'; data: Points; options: DotOptions }
  | { mark: 'ruleX'; data: readonly number[]; options: RuleXOptions }
  | { mark: 'ruleY'; data: readonly number[]; options: RuleYOptions }
  | { mark: 'text'; data: readonly number[] | Points; options: TextOptions }
  /** A tip for the point nearest the pointer along x (`Plot.pointerX`). */
  | { mark: 'tip'; data: Points; options: TipOptions };
export type PlotChart = Omit<PlotOptions, 'marks'> & { marks: PlotMark[] };
export type PlotChartLayout = {
  width: number;
  /** Series colors, in the order series are assigned. */
  palette: readonly string[];
};

/** Hover tips in Macro's menu surface; the pie's tip copies these values. */
export const CHART_TIP = {
  fill: 'var(--color-menu)',
  stroke: 'var(--color-edge)',
  fontSize: 12,
  lineHeight: 1.35,
  textPadding: 8,
  pathFilter: 'drop-shadow(0 2px 6px rgb(0 0 0 / 0.12))',
};

const STYLE = {
  fontFamily: 'inherit',
  fontSize: '11px',
  color: 'var(--color-ink-muted)',
  background: 'transparent',
  overflow: 'visible',
};
const LEGEND_STYLE = {
  fontFamily: 'inherit',
  fontSize: '11px',
  color: 'var(--color-ink-muted)',
  marginBottom: '4px',
};
const BASELINE: RuleXOptions & RuleYOptions = { stroke: 'var(--color-edge)' };
/** Average width of an 11px label character, for fitting labels to margins. */
const CHARACTER_WIDTH = 6.5;
const MARGIN_RIGHT = 16;
const VERTICAL_HEIGHT = 240;
/** Room between column labels turned 35 degrees, so their lines stay apart. */
const ROTATED_LABEL_ROOM = 24;
/** Room each label wants along a line's axis, which sets how many ticks fit. */
const POINT_LABEL_ROOM = 90;
/** Space between labels set side by side. */
const LABEL_GAP = 12;
/** Padding at each end of a line's category axis, in steps between points. */
const POINT_PADDING = 0.4;
/** Narrower than this, a column's bar would round away; its band stays exact. */
const MIN_BAR_STEP = 3;
/**
 * A crowded column's tip lists this many values, then how many more: a saved
 * query can repeat one label across most of its rows.
 */
const MAX_TIP_VALUES = 8;
/** Beyond this many points per series, line markers become noise. */
const MAX_MARKED_POINTS = 40;
const COMPACT_FROM = 10_000;

function truncate(label: string, limit: number): string {
  return label.length > limit ? `${label.slice(0, limit).trimEnd()}…` : label;
}

/** Room an unturned label takes along its axis, with space to its neighbour. */
function labelRoom(label: string): number {
  return label.length * CHARACTER_WIDTH + LABEL_GAP;
}

function longest(labels: readonly string[]): number {
  return Math.max(0, ...labels.map((label) => label.length));
}

/**
 * Every nth category, the smallest n at which no two neighbouring labels
 * overlap, given each label's `room` on categories `spacing` pixels apart.
 * An ordinal axis otherwise labels every category, and a few hundred of them
 * print over each other.
 */
function spacedTicks(
  categories: readonly string[],
  spacing: number,
  room: (label: string) => number
): string[] {
  const rooms = categories.map(room);
  const fits = (step: number) =>
    rooms.every(
      (width, index) =>
        index % step !== 0 ||
        index + step >= rooms.length ||
        (width + rooms[index + step]) / 2 <= step * spacing
    );
  let step = 1;
  while (step < categories.length && !fits(step)) step += 1;
  return categories.filter((_, index) => index % step === 0);
}

/**
 * Ticks for a date axis, whose labels name days: one on each midnight when
 * there are no more than `count`, since finer ticks would repeat a day.
 * Points that start after a midnight label their first day at the first
 * point, when its label has room before the next one across `width` pixels.
 */
function dayTicks(
  points: readonly QueryChartPoint[],
  count: number,
  width: number,
  format: (date: Date) => string
): number | Date[] {
  const times = points.flatMap((point) =>
    point.x instanceof Date ? [point.x.getTime()] : []
  );
  if (times.length === 0) return count;
  const start = Math.min(...times);
  const end = Math.max(...times);
  // Counted first, so a range of centuries never lists its days.
  if (differenceInCalendarDays(end, start) > count) return count;
  const midnights = eachDayOfInterval({ start, end }).filter(
    (day) => day.getTime() >= start
  );
  if (midnights.length > count) return count;
  const first = new Date(start);
  const next = midnights.at(0);
  if (next === undefined) return [first];
  if (next.getTime() === start) return midnights;
  const gap = ((next.getTime() - start) / (end - start)) * width;
  const room = (labelRoom(format(first)) + labelRoom(format(next))) / 2;
  return gap >= room ? [first, ...midnights] : midnights;
}

/**
 * Pins a value scale to 0–1 when every value is zero: Plot draws bars and
 * rules on a scale with no extent across the whole plot.
 */
function zeroDomain(points: readonly QueryChartPoint[]) {
  return points.some((point) => point.value !== null && point.value !== 0)
    ? {}
    : { domain: [0, 1] };
}

/** A band's width on a scale padded by `padding` steps, as Plot lays it out. */
function bandWidth(range: number, count: number, padding: number): number {
  return (range / Math.max(1, count + padding)) * (1 - padding);
}

/**
 * A tip at each bar, or at each stack, that lists the values in its column.
 * Bars a pixel wide are too close to point at one by one, so whichever bar of
 * a column the pointer lands nearest answers for the whole column. Each sits
 * where its bar is drawn, so a column's edge answers for that column.
 */
function columnTips(data: QueryChartData, grouped: boolean): QueryChartPoint[] {
  const columns = new Map<string, QueryChartPoint[]>();
  for (const point of data.points) {
    if (point.value === null) continue;
    const column = columns.get(point.label);
    if (column) column.push(point);
    else columns.set(point.label, [point]);
  }
  return Array.from(columns.values()).flatMap((column) => {
    const values = column.map(
      (point) => `${point.series}: ${formatQueryValue(point.value)}`
    );
    const more = values.length - MAX_TIP_VALUES;
    const tip = [
      column[0].label,
      ...values.slice(0, MAX_TIP_VALUES),
      ...(more > 0
        ? [t('databaseAnswers.chartMoreValues', { count: more })]
        : []),
    ].join('\n');
    return (grouped ? column : column.slice(0, 1)).map((point) => ({
      ...point,
      value: 0,
      tip,
    }));
  });
}

/** Axis numbers read as the grid prints them; large ones shorten to 25K. */
function valueFormat(points: readonly QueryChartPoint[]) {
  const largest = Math.max(
    0,
    ...points.map((point) => Math.abs(point.value ?? 0))
  );
  return (value: number) =>
    largest >= COMPACT_FROM
      ? formatAnswerNumber(value, {
          notation: 'compact',
          maximumFractionDigits: 1,
        })
      : formatQueryValue(value);
}

/**
 * Dates read as the grid prints them. When every point falls in one year,
 * ticks in that year drop it; a tick past it, such as a rounded end, keeps it.
 */
function dateFormat(points: readonly QueryChartPoint[]) {
  const years = new Set(
    points.flatMap((point) =>
      point.x instanceof Date ? [point.x.getFullYear()] : []
    )
  );
  return (date: Date) =>
    years.size === 1 && years.has(date.getFullYear())
      ? formatAnswerDayInYear(date)
      : formatAnswerDate(date);
}

export function plotChart(
  data: QueryChartData,
  layout: PlotChartLayout
): PlotChart {
  const color = {
    domain: data.series,
    range: layout.palette.slice(0, data.series.length),
    legend: data.series.length > 1,
    // Plot's legend styles are unlayered, so only inline styles win.
    style: LEGEND_STYLE,
  };
  const grouped = data.series.length > 1 && !data.stack;
  const base = { className: 'macro-chart', width: layout.width, style: STYLE };
  const rows = runsAsRows(data);
  const formatValue = data.formatValue ?? valueFormat(data.points);
  if (rows)
    return rowsChart(data, layout, { base, color, grouped, formatValue });

  const valueLabels = data.points.flatMap((point) =>
    point.value === null ? [] : [formatValue(point.value)]
  );
  const marginLeft = Math.round(
    Math.max(36, longest(valueLabels) * CHARACTER_WIDTH + 12)
  );
  const plotWidth = layout.width - marginLeft - MARGIN_RIGHT;
  const vertical = {
    ...base,
    height: VERTICAL_HEIGHT,
    marginTop: 12,
    marginRight: MARGIN_RIGHT,
    marginLeft,
    y: {
      label: null,
      grid: true,
      nice: true,
      ...zeroDomain(data.points),
      ticks: 5,
      tickFormat: formatValue,
    },
    color,
  };
  if (data.mark === 'bar') {
    // Dates and numbers keep reading left to right, as columns.
    const { axis: columnAxis, rotate } = columnLabelAxis(data, plotWidth);
    const spacing = plotWidth / data.categories.length;
    // Plot rounds bands to whole pixels, so columns this crowded would all
    // round to nothing: their bands stay exact and each bar widens to a pixel
    // about its band's middle, where the column tips measure from.
    const thin = spacing / (grouped ? data.series.length : 1) < MIN_BAR_STEP;
    const columnBand = bandWidth(plotWidth, data.categories.length, 0.2);
    const barBand = grouped
      ? bandWidth(columnBand, data.series.length, 0.1)
      : columnBand;
    const widen = Math.min(0, (barBand - 1) / 2);
    const exact = thin ? { round: false } : {};
    const position = grouped ? { x: 'series', fx: 'label' } : { x: 'label' };
    const columnLabels = thin ? undefined : barLabels(data, grouped);
    const columns: PlotMark[] = thin
      ? [
          {
            mark: 'barY',
            data: data.points,
            options: {
              ...position,
              y: 'value',
              fill: 'series',
              insetLeft: widen,
              insetRight: widen,
            },
          },
          {
            mark: 'tip',
            data: columnTips(data, grouped),
            options: { ...position, y: 0, title: 'tip', ...CHART_TIP },
          },
        ]
      : [
          {
            mark: 'barY',
            data: data.points,
            options: {
              ...position,
              y: 'value',
              fill: 'series',
              ...barEdges(data),
              title: 'tip',
              tip: CHART_TIP,
            },
          },
        ];
    return {
      ...vertical,
      marginBottom: rotate
        ? 12 + Math.min(longest(data.categories), 16) * 4
        : 28,
      ...(grouped
        ? {
            fx: { ...columnAxis, padding: 0.2, ...exact },
            x: { axis: null, domain: data.series, padding: 0.1, ...exact },
          }
        : { x: { ...columnAxis, padding: 0.2, ...exact } }),
      ...(columnLabels ? { marginTop: Math.max(18, data.goal ? 22 : 0) } : {}),
      marks: [
        ...columns,
        { mark: 'ruleY', data: [0], options: BASELINE },
        ...goalMarks(data, 'y'),
        ...(columnLabels
          ? [
              {
                mark: 'text' as const,
                data: data.points,
                options: {
                  x: 'label',
                  y: 'value',
                  text: columnLabels.text,
                  lineAnchor: 'bottom' as const,
                  dy: -5,
                  ...BAR_LABEL,
                },
              },
            ]
          : []),
      ],
    };
  }

  const ticks = Math.max(2, Math.floor(plotWidth / POINT_LABEL_ROOM));
  const x: ScaleOptions = match(data.scale)
    .with('category', () => {
      const limit = Math.max(
        4,
        Math.floor(plotWidth / ticks / CHARACTER_WIDTH)
      );
      const spacing =
        plotWidth / Math.max(1, data.categories.length - 1 + 2 * POINT_PADDING);
      return {
        type: 'point' as const,
        label: null,
        domain: data.categories,
        padding: POINT_PADDING,
        ticks: spacedTicks(data.categories, spacing, (label) =>
          labelRoom(truncate(label, limit))
        ),
        tickFormat: (label: string) => truncate(label, limit),
      };
    })
    .with('number', () => ({
      label: null,
      nice: true,
      ticks: Math.max(2, Math.floor(plotWidth / 80)),
      tickFormat: valueFormat(
        data.points.map((point) => ({
          ...point,
          value: typeof point.x === 'number' ? point.x : null,
        }))
      ),
    }))
    .with('date', () => {
      const format = dateFormat(data.points);
      return {
        type: 'time' as const,
        label: null,
        // Round to whole intervals so a few ticks still land inside the range.
        nice: true,
        ticks: dayTicks(data.points, ticks, plotWidth, format),
        tickFormat: format,
      };
    })
    .exhaustive();
  const line = {
    mark: 'lineY' as const,
    data: data.points,
    options: {
      x: 'x',
      y: 'value',
      z: 'series',
      stroke: 'series',
      strokeWidth: 2,
      title: 'tip',
      tip: CHART_TIP,
    },
  };
  const markers =
    data.points.length / data.series.length <= MAX_MARKED_POINTS
      ? [
          {
            mark: 'dot' as const,
            data: data.points,
            options: { x: 'x', y: 'value', fill: 'series', r: 3 },
          },
        ]
      : [];
  const marks: PlotMark[] = match(data.mark)
    .with('line', () => [line, ...markers])
    .with('area', () =>
      data.stack
        ? [
            {
              mark: 'areaY' as const,
              data: data.points,
              options: {
                x: 'x',
                y: 'value',
                z: 'series',
                fill: 'series',
                fillOpacity: 0.85,
                title: 'tip',
                tip: CHART_TIP,
              },
            },
            { mark: 'ruleY' as const, data: [0], options: BASELINE },
          ]
        : [
            {
              mark: 'areaY' as const,
              data: data.points,
              options: {
                x: 'x',
                y1: 0,
                y2: 'value',
                z: 'series',
                fill: 'series',
                fillOpacity: 0.16,
              },
            },
            line,
            ...markers,
            { mark: 'ruleY' as const, data: [0], options: BASELINE },
          ]
    )
    .with('scatter', () => [
      {
        mark: 'dot' as const,
        data: data.points,
        options: {
          x: 'x',
          y: 'value',
          fill: 'series',
          r: 4,
          fillOpacity: 0.85,
          stroke: 'var(--color-panel)',
          strokeWidth: 1,
          title: 'tip',
          tip: CHART_TIP,
        },
      },
    ])
    .with('pie', () => {
      throw new Error('A pie is drawn by the pie renderer, not Plot');
    })
    .exhaustive();
  return {
    ...vertical,
    marginBottom: 28,
    x,
    marks: [...marks, ...goalMarks(data, 'y')],
  };
}

/**
 * Whether bars run as rows: when the chart asks, or by default for
 * categories, whose labels read best beside their bars.
 */
function runsAsRows(data: QueryChartData): boolean {
  if (data.mark !== 'bar') return false;
  return data.orientation
    ? data.orientation === 'rows'
    : data.scale === 'category';
}

/**
 * The category axis under columns: labels side by side when they fit;
 * otherwise dates skip some and other names turn, every so many printed.
 */
function columnLabelAxis(
  data: QueryChartData,
  plotWidth: number
): { axis: ScaleOptions; rotate: boolean } {
  const labelWidth = longest(data.categories) * CHARACTER_WIDTH + 8;
  const crowded = data.categories.length * labelWidth > plotWidth;
  const thinned = crowded && !!data.thinDates && data.scale === 'date';
  const rotate = crowded && !thinned;
  const spacing = plotWidth / data.categories.length;
  const limit = crowded
    ? 16
    : Math.max(4, Math.floor(spacing / CHARACTER_WIDTH));
  const room = rotate ? () => ROTATED_LABEL_ROOM : labelRoom;
  return {
    rotate,
    axis: {
      label: null,
      domain: data.categories,
      tickSize: 0,
      tickFormat: (label: string) => truncate(label, limit),
      ...(rotate ? { tickRotate: -35 } : {}),
      ...(crowded
        ? {
            ticks: thinned
              ? calendarTicks(data.categories, spacing)
              : spacedTicks(data.categories, spacing, room),
          }
        : {}),
    },
  };
}

/**
 * A label in at most two lines of `limit` characters, broken at a space
 * where it can be; only what runs past the second line is cut.
 */
export function twoLines(label: string, limit: number): string {
  if (label.length <= limit) return label;
  const space = label.lastIndexOf(' ', limit);
  const breakAt = space > 0 ? space : limit;
  const first = label.slice(0, breakAt).trimEnd();
  const rest = label.slice(breakAt).trimStart();
  return `${first}\n${truncate(rest, limit)}`;
}

/** Steps between labelled days a reader counts by: days, then weeks. */
const CALENDAR_STEPS = [1, 2, 7, 14, 28];

/**
 * Every nth day's label, n the first calendar step at which neighbouring
 * labels fit side by side: a fortnight of days reads every other day, a
 * month every week.
 */
function calendarTicks(
  categories: readonly string[],
  spacing: number
): string[] {
  const widest = Math.max(0, ...categories.map(labelRoom));
  const step =
    CALENDAR_STEPS.find((candidate) => candidate * spacing >= widest) ??
    Math.ceil(widest / spacing);
  return categories.filter((_, index) => index % step === 0);
}

/** Most bars that each print their value; past this the axis reads better. */
const MAX_LABELLED_BARS = 8;
const BAR_LABEL = {
  fill: 'var(--color-ink-muted)',
  fontSize: 11,
  fontVariant: 'tabular-nums',
  // A halo of the card behind it keeps a label clear of lines it crosses.
  stroke: 'var(--color-surface)',
  strokeWidth: 3,
};

/**
 * Each bar's value as the chart asks to print it, and the room the longest
 * takes: only one series of a few bars, not stacked.
 */
function barLabels(
  data: QueryChartData,
  grouped: boolean
): { text: (point: QueryChartPoint) => string; room: number } | undefined {
  const label = data.barLabel;
  if (
    !label ||
    grouped ||
    data.stack ||
    data.series.length !== 1 ||
    data.categories.length > MAX_LABELLED_BARS
  )
    return undefined;
  const text = (point: QueryChartPoint) =>
    point.value === null ? '' : label(point.value);
  const room = Math.max(
    0,
    ...data.points.map((point) => text(point).length * CHARACTER_WIDTH)
  );
  return { text, room };
}

type ChartFrame = {
  base: Pick<PlotChart, 'className' | 'width' | 'style'>;
  color: PlotChart['color'];
  grouped: boolean;
  formatValue: (value: number) => string;
};

/** Categories as rows of bars, with their labels beside them. */
function rowsChart(
  data: QueryChartData,
  layout: PlotChartLayout,
  { base, color, grouped, formatValue }: ChartFrame
): PlotChart {
  // Categories read best as rows of bars with their labels beside them.
  const marginLeft = Math.round(
    Math.min(
      layout.width * 0.4,
      Math.max(48, longest(data.categories) * CHARACTER_WIDTH + 12)
    )
  );
  const limit = Math.floor((marginLeft - 12) / CHARACTER_WIDTH);
  const wraps =
    !!data.wrapLabels && data.categories.some((label) => label.length > limit);
  // Two lines need a taller row than one.
  const single = wraps ? 34 : 28;
  const band = grouped ? data.series.length * 14 + 14 : single;
  const categoryAxis = {
    label: null,
    domain: data.categories,
    tickSize: 0,
    tickPadding: 8,
    tickFormat: (label: string) =>
      wraps ? twoLines(label, limit) : truncate(label, limit),
  };
  const labels = barLabels(data, grouped);
  const marginRight = labels
    ? Math.max(MARGIN_RIGHT, labels.room + 8)
    : MARGIN_RIGHT;
  return {
    ...base,
    height: Math.max(96, data.categories.length * band + 32),
    // A goal's label sits above the plot, where its line meets the top.
    marginTop: data.goal ? 22 : 8,
    marginRight,
    marginBottom: 24,
    marginLeft,
    x: {
      label: null,
      grid: true,
      nice: true,
      ...zeroDomain(data.points),
      ticks: Math.max(
        2,
        Math.floor((layout.width - marginLeft - marginRight) / 80)
      ),
      tickFormat: formatValue,
    },
    ...(grouped
      ? {
          fy: { ...categoryAxis, padding: 0.2 },
          y: { axis: null, domain: data.series, padding: 0.1 },
        }
      : { y: { ...categoryAxis, padding: 0.3 } }),
    color,
    marks: [
      {
        mark: 'barX',
        data: data.points,
        options: {
          x: 'value',
          ...(grouped ? { y: 'series', fy: 'label' } : { y: 'label' }),
          fill: 'series',
          ...barEdges(data),
          title: 'tip',
          tip: CHART_TIP,
        },
      },
      { mark: 'ruleX', data: [0], options: BASELINE },
      ...goalMarks(data, 'x'),
      ...(labels
        ? [
            {
              mark: 'text' as const,
              data: data.points,
              options: {
                x: 'value',
                y: 'label',
                text: labels.text,
                textAnchor: 'start' as const,
                dx: 6,
                ...BAR_LABEL,
              },
            },
          ]
        : []),
    ],
  };
}

/** The colour of a goal's line and label: ink, quieter than the data. */
const GOAL_INK = 'var(--color-ink-muted)';

/**
 * A goal across the value axis: a dashed hairline, since it marks a
 * threshold rather than a grid step, labelled at its end.
 */
function goalMarks(data: QueryChartData, axis: 'x' | 'y'): PlotMark[] {
  const goal = data.goal;
  if (!goal) return [];
  const line = {
    stroke: GOAL_INK,
    strokeWidth: 1.25,
    strokeDasharray: '4 3',
  };
  const label = {
    text: () => goal.label,
    fill: GOAL_INK,
    fontSize: 11,
    fontWeight: 500,
    stroke: 'var(--color-surface)',
    strokeWidth: 3,
  };
  return axis === 'y'
    ? [
        {
          mark: 'ruleY',
          data: [goal.value],
          options: { y: (v) => v, ...line },
        },
        {
          mark: 'text',
          data: [goal.value],
          options: {
            y: (v: number) => v,
            frameAnchor: 'right',
            textAnchor: 'end',
            dy: -7,
            ...label,
          },
        },
      ]
    : [
        {
          mark: 'ruleX',
          data: [goal.value],
          options: { x: (v) => v, ...line },
        },
        {
          mark: 'text',
          data: [goal.value],
          options: {
            x: (v: number) => v,
            frameAnchor: 'top',
            dy: -10,
            ...label,
          },
        },
      ];
}

/** Stacked segments part with a hairline of the panel; lone bars round off. */
function barEdges(data: QueryChartData) {
  return data.stack && data.series.length > 1
    ? { stroke: 'var(--color-panel)', strokeWidth: 1 }
    : { rx: 2 };
}
