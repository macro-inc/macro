import {
  plotChart,
  twoLines,
} from '@app/features/database-query/core/query-chart-plot';
import { describe, expect, it } from 'vitest';
import type { WidgetOf } from '../view';
import { chartData } from './chart';

const chart = (
  kind: 'bar' | 'line',
  labels: string[],
  series: WidgetOf<'chart'>['series']
): WidgetOf<'chart'> => ({
  type: 'chart',
  kind,
  title: 'Trial starts per day',
  labels,
  series,
});

describe('a chart widget', () => {
  it('draws one point per label and series, in order', () => {
    const data = chartData(
      chart(
        'bar',
        ['North', 'South'],
        [
          { name: 'Trials', values: [4, 7] },
          { name: 'Paid', values: [1, 0] },
        ]
      )
    );
    expect(data.mark).toBe('bar');
    expect(data.title).toBe('Trial starts per day');
    expect(data.scale).toBe('category');
    expect(data.categories).toEqual(['North', 'South']);
    expect(data.series).toEqual(['Trials', 'Paid']);
    expect(data.stack).toBe(false);
    expect(data.omitted).toBe(0);
    expect(
      data.points.map(({ x, series, value }) => ({ x, series, value }))
    ).toEqual([
      { x: 'North', series: 'Trials', value: 4 },
      { x: 'South', series: 'Trials', value: 7 },
      { x: 'North', series: 'Paid', value: 1 },
      { x: 'South', series: 'Paid', value: 0 },
    ]);
    expect(data.points[3].tip).toBe('South\nPaid: 0');
  });

  it('reads calendar days as dates, on a time axis for a line', () => {
    const data = chartData(
      chart(
        'line',
        ['2026-11-20', '2026-11-21'],
        [{ name: 'Trials', values: [3, 5] }]
      )
    );
    expect(data.scale).toBe('date');
    expect(data.categories).toEqual(['Nov 20', 'Nov 21']);
    expect(data.points.map((point) => point.x)).toEqual([
      new Date(2026, 10, 20),
      new Date(2026, 10, 21),
    ]);
    expect(data.points[0].tip).toBe('Nov 20\nTrials: 3');
  });

  it('puts days in calendar order, each value with its day', () => {
    const labels = ['2026-11-23', '2026-11-20', '2026-11-22', '2026-11-21'];
    const series = [{ name: 'Trials', values: [4, 1, 3, 2] }];
    const line = chartData(chart('line', labels, series));
    expect(line.categories).toEqual(['Nov 20', 'Nov 21', 'Nov 22', 'Nov 23']);
    expect(line.points.map(({ x, value }) => ({ x, value }))).toEqual([
      { x: new Date(2026, 10, 20), value: 1 },
      { x: new Date(2026, 10, 21), value: 2 },
      { x: new Date(2026, 10, 22), value: 3 },
      { x: new Date(2026, 10, 23), value: 4 },
    ]);
    const bar = chartData(chart('bar', labels, series));
    expect(bar.points.map(({ x, value }) => [x, value])).toEqual([
      ['Nov 20', 1],
      ['Nov 21', 2],
      ['Nov 22', 3],
      ['Nov 23', 4],
    ]);
  });

  it('reads years before 100 as written', () => {
    const data = chartData(
      chart(
        'line',
        ['1901-03-01', '0001-03-01'],
        [{ name: 'Trials', values: [2, 1] }]
      )
    );
    expect(data.points.map((point) => (point.x as Date).getFullYear())).toEqual(
      [1, 1901]
    );
    expect(new Set(data.categories).size).toBe(2);
    // Too many days to tick each one, counted without listing them.
    const plot = plotChart(data, { width: 400, palette: ['one'] });
    expect(typeof plot.x?.ticks).toBe('number');
    const zero = chartData(
      chart(
        'line',
        ['0000-01-01', '0000-01-02'],
        [{ name: 'Trials', values: [1, 2] }]
      )
    );
    expect(zero.scale).toBe('date');
    // Years 0 and 1 both print as 1, so their days stay as written.
    const alike = ['0000-01-01', '0001-01-01'];
    const both = chartData(
      chart('bar', alike, [{ name: 'Trials', values: [1, 2] }])
    );
    expect(both.scale).toBe('category');
    expect(both.categories).toEqual(alike);
  });

  it('keeps labels as text when a day was skipped in this time zone', () => {
    const zone = process.env.TZ;
    // Samoa moved across the date line, skipping Dec 30, 2011.
    process.env.TZ = 'Pacific/Apia';
    try {
      const labels = ['2011-12-29', '2011-12-30', '2011-12-31'];
      const data = chartData(
        chart('line', labels, [{ name: 'Trials', values: [1, 2, 3] }])
      );
      expect(data.scale).toBe('category');
      expect(data.categories).toEqual(labels);
    } finally {
      process.env.TZ = zone;
    }
  });

  it('ticks each day once on a line over fewer days than ticks', () => {
    const data = chartData(
      chart(
        'line',
        ['2026-11-20', '2026-11-21'],
        [{ name: 'Trials', values: [3, 5] }]
      )
    );
    const plot = plotChart(data, { width: 400, palette: ['one'] });
    expect(plot.x?.ticks).toEqual([
      new Date(2026, 10, 20),
      new Date(2026, 10, 21),
    ]);
  });

  it('keeps bars of days in bands labelled by day', () => {
    const data = chartData(
      chart('bar', ['2026-11-20'], [{ name: 'Trials', values: [3] }])
    );
    expect(data.scale).toBe('date');
    expect(data.points[0].x).toBe('Nov 20');
  });

  it('names the year when the days span more than one', () => {
    const data = chartData(
      chart(
        'line',
        ['2026-12-31', '2027-01-01'],
        [{ name: 'Trials', values: [3, 5] }]
      )
    );
    expect(data.categories).toEqual(['Dec 31, 2026', 'Jan 1, 2027']);
  });

  it('treats labels that are not all real days as categories', () => {
    for (const labels of [
      ['2026-11-20', 'Later'],
      ['2026-02-30'],
      ['2026-11-20T09:00'],
    ]) {
      const data = chartData(
        chart('line', labels, [{ name: 'Trials', values: labels.map(() => 1) }])
      );
      expect(data.scale).toBe('category');
      expect(data.categories).toEqual(labels);
    }
  });

  it('leaves a missing value as a gap', () => {
    const data = chartData(
      chart('line', ['A', 'B'], [{ name: 'Trials', values: [1, null] }])
    );
    expect(data.points[1].value).toBeNull();
  });
});

describe('a generative chart', () => {
  const revenue = (extra: Partial<WidgetOf<'chart'>>): WidgetOf<'chart'> => ({
    type: 'chart',
    kind: 'bar',
    title: 'Revenue by plan',
    labels: ['Oct', 'Nov'],
    series: [
      { name: 'Team', values: [64800, 78400] },
      { name: 'Enterprise', values: [71400, 76200] },
    ],
    ...extra,
  });

  it('stacks, formats its axis and tips, and draws its goal', () => {
    const data = chartData(
      revenue({
        stacked: true,
        format: { style: 'currency', currency: 'USD', decimals: 0 },
        goal: 150000,
      })
    );
    expect(data.stack).toBe(true);
    expect(data.formatValue?.(40000)).toBe('$40K');
    expect(data.points[1].tip).toBe('Nov\nTeam: $78,400');
    expect(data.goal).toEqual({ value: 150000, label: 'Goal $150K' });

    const plot = plotChart(
      { ...data, orientation: 'columns' },
      { width: 600, palette: ['red', 'blue'] }
    );
    const marks = plot.marks.map((mark) => mark.mark);
    expect(marks).toContain('barY');
    expect(marks).toContain('text');
    expect(
      plot.marks.find(
        (mark) => mark.mark === 'ruleY' && mark.data[0] === 150000
      )
    ).toBeTruthy();
  });

  it('runs bars as rows when asked', () => {
    const plot = plotChart(chartData(revenue({ horizontal: true })), {
      width: 600,
      palette: ['red', 'blue'],
    });
    expect(plot.marks[0].mark).toBe('barX');
  });

  it('is a pie’s data as a donut, with no goal', () => {
    const data = chartData(
      revenue({
        kind: 'donut',
        goal: 3,
        series: [{ name: 'Hours', values: [1, 2] }],
      })
    );
    expect(data.mark).toBe('pie');
    expect(data.goal).toBeUndefined();
  });

  it('puts calendar days of an area on a time axis', () => {
    const data = chartData(
      revenue({
        kind: 'area',
        labels: ['2026-11-20', '2026-11-21'],
        series: [{ name: 'Tickets', values: [3, 5] }],
      })
    );
    expect(data.points[0].x).toEqual(new Date(2026, 10, 20));
  });
});

describe('crowded labels', () => {
  it('wrap a long row name onto two lines before cutting it', () => {
    expect(twoLines('Checkout launches in 3 new currencies', 16)).toBe(
      'Checkout\nlaunches in 3 ne…'
    );
    expect(twoLines('eNPS', 16)).toBe('eNPS');
  });

  it('label dated columns at a calendar step', () => {
    const days = Array.from(
      { length: 21 },
      (_, index) => `2026-11-${String(index + 10).padStart(2, '0')}`
    );
    const data = {
      ...chartData(
        chart('bar', days, [{ name: 'Received', values: days.map(() => 5) }])
      ),
      orientation: 'columns' as const,
      thinDates: true,
    };
    const plot = plotChart(data, { width: 340, palette: ['blue'] });
    const ticks = (plot.x as { ticks?: string[] }).ticks;
    expect(ticks).toEqual(['Nov 10', 'Nov 17', 'Nov 24']);
  });
});
