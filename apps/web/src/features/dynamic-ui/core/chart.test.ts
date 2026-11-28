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
