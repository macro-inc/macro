import type {
  DatabaseQueryChart,
  DatabaseQueryChartMode,
} from '@macro-inc/lexical-core/nodes/databaseQueryData';
import { describe, expect, it } from 'vitest';
import { unknownNames } from './answer-cell';
import type { QueryAnswer } from './query';
import { prepareQueryChart } from './query-chart';
import { CHART_TIP, plotChart } from './query-chart-plot';

const palette = ['one', 'two', 'three'];

const status: QueryAnswer = {
  columns: [
    { name: 'Status', kind: 'text' },
    { name: 'Count', kind: 'number' },
    { name: 'Hours', kind: 'number' },
  ],
  rows: [
    [
      { type: 'text', value: 'Todo' },
      { type: 'number', value: 3 },
      { type: 'number', value: 12 },
    ],
    [
      { type: 'text', value: 'Done' },
      { type: 'number', value: 2 },
      { type: 'number', value: 30 },
    ],
  ],
  rowIds: [],
  readTables: [],
  readDatabaseIds: [],
  truncatedTables: [],
};

const daily: QueryAnswer = {
  ...status,
  columns: [
    { name: 'Day', kind: 'date' },
    { name: 'Signups', kind: 'number' },
    { name: 'Churn', kind: 'number' },
  ],
  rows: [
    [
      { type: 'date', value: '2026-01-01T00:00:00Z' },
      { type: 'number', value: 2 },
      { type: 'number', value: 1 },
    ],
    [
      { type: 'date', value: '2026-01-04T00:00:00Z' },
      { type: 'number', value: 20 },
      { type: 'number', value: 3 },
    ],
    [
      { type: 'date', value: '2026-02-10T00:00:00Z' },
      { type: 'number', value: 12 },
      { type: 'number', value: 2 },
    ],
  ],
};

function chartData(
  answer: QueryAnswer,
  mode: DatabaseQueryChartMode,
  config: DatabaseQueryChart
) {
  const prepared = prepareQueryChart(answer, mode, config, unknownNames);
  if (!prepared.data) throw new Error(prepared.error);
  return prepared.data;
}

function formatter(format: unknown) {
  if (typeof format !== 'function') throw new Error('Expected a tick format');
  return format as (value: unknown) => string;
}

describe('chart spec to Plot options', () => {
  it('draws an old saved bar chart as horizontal bars over its categories', () => {
    const data = chartData(status, 'bar', { x: 'Status', y: ['Count'] });
    expect(plotChart(data, { width: 400, palette })).toEqual({
      className: 'macro-chart',
      width: 400,
      height: 96,
      marginTop: 8,
      marginRight: 16,
      marginBottom: 24,
      marginLeft: 48,
      style: {
        fontFamily: 'inherit',
        fontSize: '11px',
        color: 'var(--color-ink-muted)',
        background: 'transparent',
        overflow: 'visible',
      },
      x: {
        label: null,
        grid: true,
        nice: true,
        ticks: 4,
        tickFormat: expect.any(Function),
      },
      y: {
        label: null,
        domain: ['Todo', 'Done'],
        padding: 0.3,
        tickSize: 0,
        tickPadding: 8,
        tickFormat: expect.any(Function),
      },
      color: {
        domain: ['Count'],
        range: ['one'],
        legend: false,
        style: {
          fontFamily: 'inherit',
          fontSize: '11px',
          color: 'var(--color-ink-muted)',
          marginBottom: '4px',
        },
      },
      marks: [
        {
          mark: 'barX',
          data: data.points,
          options: {
            x: 'value',
            y: 'label',
            fill: 'series',
            rx: 2,
            title: 'tip',
            tip: CHART_TIP,
          },
        },
        { mark: 'ruleX', data: [0], options: { stroke: 'var(--color-edge)' } },
      ],
    });
  });

  it('groups several series within each category and stacks them on request', () => {
    const grouped = chartData(status, 'bar', {
      x: 'Status',
      y: ['Count', 'Hours'],
    });
    const groupedChart = plotChart(grouped, { width: 400, palette });
    expect(groupedChart.height).toBe(2 * (2 * 14 + 14) + 32);
    expect(groupedChart.color).toMatchObject({
      domain: ['Count', 'Hours'],
      range: ['one', 'two'],
      legend: true,
    });
    expect(groupedChart.fy).toEqual({
      label: null,
      domain: ['Todo', 'Done'],
      padding: 0.2,
      tickSize: 0,
      tickPadding: 8,
      tickFormat: expect.any(Function),
    });
    expect(groupedChart.y).toEqual({
      axis: null,
      domain: ['Count', 'Hours'],
      padding: 0.1,
    });
    expect(groupedChart.marks[0]).toEqual({
      mark: 'barX',
      data: grouped.points,
      options: {
        x: 'value',
        y: 'series',
        fy: 'label',
        fill: 'series',
        rx: 2,
        title: 'tip',
        tip: CHART_TIP,
      },
    });

    const stacked = chartData(status, 'bar', {
      x: 'Status',
      y: ['Count', 'Hours'],
      stack: true,
    });
    const stackedChart = plotChart(stacked, { width: 400, palette });
    expect(stackedChart.fy).toBeUndefined();
    expect(stackedChart.marks[0]).toEqual({
      mark: 'barX',
      data: stacked.points,
      options: {
        x: 'value',
        y: 'label',
        fill: 'series',
        stroke: 'var(--color-panel)',
        strokeWidth: 1,
        title: 'tip',
        tip: CHART_TIP,
      },
    });
  });

  it('draws bars over dates as columns in row order', () => {
    const data = chartData(daily, 'bar', { x: 'Day', y: ['Signups'] });
    const chart = plotChart(data, { width: 400, palette });
    expect(chart.height).toBe(240);
    expect(chart.x).toEqual({
      label: null,
      domain: ['Jan 1, 2026', 'Jan 4, 2026', 'Feb 10, 2026'],
      padding: 0.2,
      tickSize: 0,
      tickFormat: expect.any(Function),
    });
    expect(chart.marks).toEqual([
      {
        mark: 'barY',
        data: data.points,
        options: {
          x: 'label',
          y: 'value',
          fill: 'series',
          rx: 2,
          title: 'tip',
          tip: CHART_TIP,
        },
      },
      { mark: 'ruleY', data: [0], options: { stroke: 'var(--color-edge)' } },
    ]);
  });

  it('draws a line over a time axis with a marker at each point', () => {
    const data = chartData(daily, 'line', {
      x: 'Day',
      y: ['Signups', 'Churn'],
    });
    const chart = plotChart(data, { width: 400, palette });
    expect(chart).toMatchObject({
      height: 240,
      marginTop: 12,
      marginRight: 16,
      marginBottom: 28,
      marginLeft: 36,
      x: { type: 'time', label: null, nice: true, ticks: 3 },
      y: { label: null, grid: true, nice: true, ticks: 5 },
      color: {
        domain: ['Signups', 'Churn'],
        range: ['one', 'two'],
        legend: true,
      },
    });
    expect(chart.marks).toEqual([
      {
        mark: 'lineY',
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
      },
      {
        mark: 'dot',
        data: data.points,
        options: { x: 'x', y: 'value', fill: 'series', r: 3 },
      },
    ]);
    expect(formatter(chart.x?.tickFormat)(new Date(2026, 1, 10))).toBe(
      'Feb 10'
    );
    // A rounded axis end in the next year says which year it is.
    expect(formatter(chart.x?.tickFormat)(new Date(2027, 0, 1))).toBe(
      'Jan 1, 2027'
    );
  });

  it('draws areas from zero, overlapping unless stacked', () => {
    const overlap = chartData(daily, 'area', {
      x: 'Day',
      y: ['Signups', 'Churn'],
    });
    expect(plotChart(overlap, { width: 400, palette }).marks).toEqual([
      {
        mark: 'areaY',
        data: overlap.points,
        options: {
          x: 'x',
          y1: 0,
          y2: 'value',
          z: 'series',
          fill: 'series',
          fillOpacity: 0.16,
        },
      },
      {
        mark: 'lineY',
        data: overlap.points,
        options: {
          x: 'x',
          y: 'value',
          z: 'series',
          stroke: 'series',
          strokeWidth: 2,
          title: 'tip',
          tip: CHART_TIP,
        },
      },
      {
        mark: 'dot',
        data: overlap.points,
        options: { x: 'x', y: 'value', fill: 'series', r: 3 },
      },
      { mark: 'ruleY', data: [0], options: { stroke: 'var(--color-edge)' } },
    ]);
    const stacked = chartData(daily, 'area', {
      x: 'Day',
      y: ['Signups', 'Churn'],
      stack: true,
    });
    expect(plotChart(stacked, { width: 400, palette }).marks).toEqual([
      {
        mark: 'areaY',
        data: stacked.points,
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
      { mark: 'ruleY', data: [0], options: { stroke: 'var(--color-edge)' } },
    ]);
  });

  it('draws a scatter as dots on numeric axes', () => {
    const data = chartData(status, 'scatter', { x: 'Count', y: ['Hours'] });
    const chart = plotChart(data, { width: 400, palette });
    expect(chart.x).toEqual({
      label: null,
      nice: true,
      ticks: 4,
      tickFormat: expect.any(Function),
    });
    expect(chart.marks).toEqual([
      {
        mark: 'dot',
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
    ]);
  });

  it('formats ticks the way the grid formats values', () => {
    const big: QueryAnswer = {
      ...status,
      rows: [
        [
          { type: 'text', value: 'Todo' },
          { type: 'number', value: 1200 },
          { type: 'number', value: 12 },
        ],
        [
          { type: 'text', value: 'Done' },
          { type: 'number', value: 25000 },
          { type: 'number', value: 30 },
        ],
      ],
    };
    const small = plotChart(
      chartData(status, 'line', { x: 'Status', y: ['Hours'] }),
      { width: 400, palette }
    );
    expect(formatter(small.y?.tickFormat)(1500)).toBe('1,500');
    const compact = plotChart(
      chartData(big, 'line', { x: 'Status', y: ['Count'] }),
      { width: 400, palette }
    );
    expect(formatter(compact.y?.tickFormat)(25000)).toBe('25K');
    const years = plotChart(
      chartData(
        {
          ...daily,
          rows: [
            [
              { type: 'date', value: '2025-12-30T00:00:00Z' },
              { type: 'number', value: 2 },
              { type: 'number', value: 1 },
            ],
            [
              { type: 'date', value: '2026-01-04T00:00:00Z' },
              { type: 'number', value: 20 },
              { type: 'number', value: 3 },
            ],
          ],
        },
        'line',
        { x: 'Day', y: ['Signups'] }
      ),
      { width: 400, palette }
    );
    expect(formatter(years.x?.tickFormat)(new Date(2026, 0, 4))).toBe(
      'Jan 4, 2026'
    );
  });

  it('truncates long category labels to the room beside the bars', () => {
    const long: QueryAnswer = {
      ...status,
      rows: [
        [
          { type: 'text', value: 'A very long status name that keeps going' },
          { type: 'number', value: 3 },
          { type: 'number', value: 1 },
        ],
        [
          { type: 'text', value: 'Done' },
          { type: 'number', value: 2 },
          { type: 'number', value: 1 },
        ],
      ],
    };
    const chart = plotChart(
      chartData(long, 'bar', { x: 'Status', y: ['Count'] }),
      { width: 300, palette }
    );
    expect(chart.marginLeft).toBe(120);
    expect(
      formatter(chart.y?.tickFormat)('A very long status name that keeps going')
    ).toBe('A very long stat…');
    expect(formatter(chart.y?.tickFormat)('Done')).toBe('Done');
  });

  it('rotates column labels that would collide', () => {
    const crowded: QueryAnswer = {
      ...daily,
      rows: Array.from({ length: 12 }, (_, day) => [
        { type: 'date', value: `2026-03-${String(day + 10)}T00:00:00Z` },
        { type: 'number', value: day },
        { type: 'number', value: 1 },
      ]),
    };
    const chart = plotChart(
      chartData(crowded, 'bar', { x: 'Day', y: ['Signups'] }),
      { width: 400, palette }
    );
    expect(chart.x).toMatchObject({ tickRotate: -35 });
    expect(chart.marginBottom).toBe(60);
  });

  it('labels every nth column when even turned labels would collide', () => {
    const crowded: QueryAnswer = {
      ...daily,
      rows: Array.from({ length: 60 }, (_, day) => [
        {
          type: 'date',
          value: new Date(Date.UTC(2026, 2, day + 1)).toISOString(),
        },
        { type: 'number', value: day },
        { type: 'number', value: 1 },
      ]),
    };
    const data = chartData(crowded, 'bar', { x: 'Day', y: ['Signups'] });
    const chart = plotChart(data, { width: 400, palette });
    const ticks = chart.x?.ticks;
    if (!Array.isArray(ticks)) throw new Error('Expected tick values');
    // 60 columns turned 35 degrees need 24px each; 400px holds about 15.
    expect(ticks.length).toBeLessThanOrEqual(15);
    const step = data.categories.indexOf(ticks[1]);
    expect(step).toBeGreaterThan(1);
    expect(ticks).toEqual(
      data.categories.filter((_, index) => index % step === 0)
    );
  });

  it('labels every nth point along a line over many categories', () => {
    const hourly: QueryAnswer = {
      ...status,
      rows: Array.from({ length: 300 }, (_, hour) => [
        { type: 'text', value: `Hour ${hour}` },
        { type: 'number', value: hour % 3 },
        { type: 'number', value: 1 },
      ]),
    };
    const data = chartData(hourly, 'line', { x: 'Status', y: ['Count'] });
    expect(data.scale).toBe('category');
    const chart = plotChart(data, { width: 600, palette });
    const ticks = chart.x?.ticks;
    if (!Array.isArray(ticks)) throw new Error('Expected tick values');
    // "Hour 299" takes about 64px, and 300 points sit under 2px apart.
    expect(ticks[0]).toBe('Hour 0');
    expect(ticks[1]).toBe('Hour 36');
    expect(ticks.length).toBe(9);
  });

  it('labels every category that fits', () => {
    const chart = plotChart(
      chartData(status, 'line', { x: 'Status', y: ['Count'] }),
      { width: 600, palette }
    );
    expect(chart.x?.ticks).toEqual(['Todo', 'Done']);
  });

  it('labels short categories on a narrow line', () => {
    const short: QueryAnswer = {
      ...status,
      rows: ['A', 'B'].map((name) => [
        { type: 'text', value: name },
        { type: 'number', value: 1 },
        { type: 'number', value: 1 },
      ]),
    };
    const chart = plotChart(
      chartData(short, 'line', { x: 'Status', y: ['Count'] }),
      { width: 220, palette }
    );
    expect(chart.x?.ticks).toEqual(['A', 'B']);
  });

  it('labels short categories beside a long one', () => {
    const mixed: QueryAnswer = {
      ...status,
      rows: ['Long category', 'A', 'B'].map((name) => [
        { type: 'text', value: name },
        { type: 'number', value: 1 },
        { type: 'number', value: 1 },
      ]),
    };
    const chart = plotChart(
      chartData(mixed, 'line', { x: 'Status', y: ['Count'] }),
      { width: 220, palette }
    );
    expect(chart.x?.ticks).toEqual(['Long category', 'A', 'B']);
  });

  it('spaces labels on points under a pixel apart by their full width', () => {
    const dense: QueryAnswer = {
      ...status,
      rows: Array.from({ length: 300 }, (_, index) => [
        { type: 'text', value: `Category ${String(index).padStart(3, '0')}` },
        { type: 'number', value: 1 },
        { type: 'number', value: 1 },
      ]),
    };
    const chart = plotChart(
      chartData(dense, 'line', { x: 'Status', y: ['Count'] }),
      { width: 220, palette }
    );
    // 168px over 300 points; "Category 000" takes 90px with its gap.
    expect(chart.x?.ticks).toEqual(['Category 000', 'Category 161']);
  });

  it('draws columns too crowded for a bar a pixel wide, unrounded', () => {
    const crowded: QueryAnswer = {
      ...daily,
      columns: [
        { name: 'Day', kind: 'date' },
        ...['A', 'B', 'C', 'D', 'E'].map((name) => ({
          name,
          kind: 'number' as const,
        })),
      ],
      rows: Array.from({ length: 300 }, (_, day) => [
        {
          type: 'date',
          value: new Date(Date.UTC(2026, 0, day + 1)).toISOString(),
        },
        ...Array.from({ length: 5 }, (_, series) => ({
          type: 'number' as const,
          value: day + series,
        })),
      ]),
    };
    const data = chartData(crowded, 'bar', {
      x: 'Day',
      y: ['A', 'B', 'C', 'D', 'E'],
    });
    const chart = plotChart(data, { width: 800, palette });
    expect(chart.fx).toMatchObject({ round: false });
    expect(chart.x).toMatchObject({ round: false });
    const bars = chart.marks[0];
    if (bars.mark !== 'barY') throw new Error('Expected bars');
    expect(bars.options).toMatchObject({
      x: 'series',
      fx: 'label',
      y: 'value',
      fill: 'series',
    });
    // 748px over 300 days of five series: each band is about a third of a
    // pixel, and its bar widens by the rest of a pixel about its middle.
    const widen = bars.options.insetLeft as number;
    expect(bars.options.insetRight).toBe(widen);
    expect(widen).toBeLessThan(-0.3);
    expect(widen).toBeGreaterThan(-0.5);
    expect(bars.options).not.toHaveProperty('tip');
    // Bars this close are not pointed at one by one: each bar's tip lists
    // its whole day, so the bar nearest the pointer answers for its day.
    const tips = chart.marks[1];
    if (tips.mark !== 'tip') throw new Error('Expected tips');
    expect(tips.options).toEqual({
      x: 'series',
      fx: 'label',
      y: 0,
      title: 'tip',
      ...CHART_TIP,
    });
    expect(tips.data).toHaveLength(data.points.length);
    const second = tips.data.filter((tip) => tip.label === data.categories[1]);
    expect(second.map((tip) => tip.series)).toEqual(['A', 'B', 'C', 'D', 'E']);
    for (const tip of second) {
      expect(tip.tip).toBe(
        [data.categories[1], 'A: 1', 'B: 2', 'C: 3', 'D: 4', 'E: 5'].join('\n')
      );
    }
    const roomy = plotChart(
      chartData(daily, 'bar', { x: 'Day', y: ['Signups', 'Churn'] }),
      { width: 400, palette }
    );
    expect(roomy.marks[0].mark).toBe('barY');
    expect(roomy.fx).not.toHaveProperty('round');
  });

  it('answers a crowded stack with one tip for the whole column', () => {
    const crowded: QueryAnswer = {
      ...daily,
      rows: Array.from({ length: 60 }, (_, day) => [
        {
          type: 'date',
          value: new Date(Date.UTC(2026, 0, day + 1)).toISOString(),
        },
        day === 1 ? null : { type: 'number', value: 1 },
        { type: 'number', value: day === 2 ? -2 : 2 },
      ]),
    };
    const data = chartData(crowded, 'bar', {
      x: 'Day',
      y: ['Signups', 'Churn'],
      stack: true,
    });
    const chart = plotChart(data, { width: 220, palette });
    // Plot stacks the bars, as it does columns with room.
    expect(chart.marks[0]).toMatchObject({
      mark: 'barY',
      options: { x: 'label', y: 'value', fill: 'series' },
    });
    const day = (index: number) => data.categories[index];
    // Hovering anywhere on a stack names all of it, a missing value left out.
    const tips = chart.marks[1];
    if (tips.mark !== 'tip') throw new Error('Expected tips');
    expect(tips.data.slice(0, 2).map((tip) => tip.tip)).toEqual([
      `${day(0)}\nSignups: 1\nChurn: 2`,
      `${day(1)}\nChurn: 2`,
    ]);
  });

  it('lists eight values in a crowded column’s tip, then how many more', () => {
    // 120 days, the first repeated across 181 rows of a 300-row result.
    const dates = [
      ...Array.from({ length: 181 }, () => 0),
      ...Array.from({ length: 119 }, (_, day) => day + 1),
    ];
    const repeated: QueryAnswer = {
      ...daily,
      columns: daily.columns.slice(0, 2),
      rows: dates.map((day, row) => [
        {
          type: 'date',
          value: new Date(Date.UTC(2026, 0, day + 1)).toISOString(),
        },
        { type: 'number', value: row + 1 },
      ]),
    };
    const data = chartData(repeated, 'bar', { x: 'Day', y: ['Signups'] });
    const chart = plotChart(data, { width: 320, palette });
    const tips = chart.marks[1];
    if (tips.mark !== 'tip') throw new Error('Expected tips');
    expect(tips.data[0].tip.split('\n')).toEqual([
      data.categories[0],
      ...Array.from({ length: 8 }, (_, row) => `Signups: ${row + 1}`),
      '+173 more',
    ]);
    expect(tips.data[1].tip.split('\n')).toEqual([
      data.categories[1],
      'Signups: 182',
    ]);
  });

  it('keeps a scale where every value is zero', () => {
    const zero = (rows: number): QueryAnswer => ({
      ...status,
      rows: Array.from({ length: rows }, (_, index) => [
        { type: 'text', value: `Team ${index}` },
        { type: 'number', value: 0 },
        { type: 'number', value: index },
      ]),
    });
    const columns = plotChart(
      chartData(
        {
          ...zero(60),
          columns: [{ name: 'Day', kind: 'date' }, ...status.columns.slice(1)],
          rows: zero(60).rows.map(([, ...values], day) => [
            {
              type: 'date',
              value: new Date(Date.UTC(2026, 0, day + 1)).toISOString(),
            },
            ...values,
          ]),
        },
        'bar',
        { x: 'Day', y: ['Count'] }
      ),
      { width: 220, palette }
    );
    expect(columns.marks[0].mark).toBe('barY');
    expect(columns.y).toMatchObject({ domain: [0, 1] });
    const bars = plotChart(
      chartData(zero(3), 'bar', { x: 'Status', y: ['Count'] }),
      { width: 400, palette }
    );
    expect(bars.x).toMatchObject({ domain: [0, 1] });
    const counted = plotChart(
      chartData(zero(3), 'bar', { x: 'Status', y: ['Hours'] }),
      { width: 400, palette }
    );
    expect(counted.x).not.toHaveProperty('domain');
  });

  it('labels each day of a short time axis once, the first where it has room', () => {
    const ticks = (from: Date, to: Date, width: number) => {
      const answer: QueryAnswer = {
        ...daily,
        rows: [from, to].map((moment) => [
          { type: 'date', value: moment.toISOString() },
          { type: 'number', value: 2 },
          { type: 'number', value: 1 },
        ]),
      };
      return plotChart(
        chartData(answer, 'line', { x: 'Day', y: ['Signups'] }),
        { width, palette }
      ).x?.ticks;
    };
    // An evening to a morning: Nov 20 at the first point, Nov 21 at midnight.
    for (const width of [220, 400]) {
      expect(
        ticks(new Date(2026, 10, 20, 18), new Date(2026, 10, 21, 6), width)
      ).toEqual([new Date(2026, 10, 20, 18), new Date(2026, 10, 21)]);
    }
    // An hour before midnight leaves Nov 20's label no room before Nov 21's.
    expect(
      ticks(new Date(2026, 10, 20, 23), new Date(2026, 10, 22, 2), 220)
    ).toEqual([new Date(2026, 10, 21), new Date(2026, 10, 22)]);
    // More midnights than ticks fit: Plot picks the ticks.
    expect(
      typeof ticks(new Date(2026, 10, 1), new Date(2026, 10, 20), 220)
    ).toBe('number');
  });
});
