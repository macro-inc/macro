import type {
  DatabaseQueryChart,
  DatabaseQueryChartMode,
} from '@macro-inc/lexical-core/nodes/databaseQueryData';
import { render, waitFor } from '@solidjs/testing-library';
import { describe, expect, it, vi } from 'vitest';
import { unknownNames } from '../core/answer-cell';
import type { QueryAnswer } from '../core/query';
import { prepareQueryChart } from '../core/query-chart';
import { QueryChart } from './query-chart';

vi.mock('@solid-primitives/resize-observer', () => ({
  createElementSize: () => ({ width: 346, height: 300 }),
}));

const answer: QueryAnswer = {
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
  rowIds: [],
  readTables: [],
  readDatabaseIds: [],
  truncatedTables: [],
};

function chartData(mode: DatabaseQueryChartMode, config: DatabaseQueryChart) {
  const prepared = prepareQueryChart(answer, mode, config, unknownNames);
  if (!prepared.data) throw new Error(prepared.error);
  return prepared.data;
}

describe('database chart', () => {
  it.each([
    ['bar', 'bar'],
    ['line', 'line'],
    ['area', 'area'],
    ['scatter', 'dot'],
  ] as const)(
    'draws a %s chart as Plot %s marks in an SVG',
    async (mode, mark) => {
      const rendered = render(() => (
        <QueryChart data={chartData(mode, { x: 'Day', y: ['Signups'] })} />
      ));
      const chart = rendered.getByRole('img', {
        name: new RegExp(`^Signups by Day\\. ${mode} chart\\.$`, 'i'),
      });
      await waitFor(() =>
        expect(chart.querySelector(`svg g[aria-label="${mark}"]`)).toBeTruthy()
      );
      expect(chart.querySelectorAll('svg').length).toBe(1);
      rendered.unmount();
    }
  );

  it('holds the chart’s height while Plot loads', () => {
    const rendered = render(() => (
      <QueryChart data={chartData('line', { x: 'Day', y: ['Signups'] })} />
    ));
    const chart = rendered.getByRole('img');
    expect(chart.getAttribute('aria-busy')).toBe('true');
    expect(chart.style.height).toBe('240px');
    rendered.unmount();
  });

  it('adds a color legend when there are several series', async () => {
    const rendered = render(() => (
      <QueryChart
        data={chartData('line', { x: 'Day', y: ['Signups', 'Churn'] })}
      />
    ));
    await waitFor(() =>
      expect(
        Array.from(
          rendered.container.querySelectorAll('.macro-chart-swatch'),
          (swatch) => swatch.textContent
        )
      ).toEqual(['Signups', 'Churn'])
    );
    rendered.unmount();
  });

  it('still draws a pie, labelling the slices that have room', () => {
    const shares: QueryAnswer = {
      ...answer,
      columns: [
        { name: 'Status', kind: 'text' },
        { name: 'Count', kind: 'number' },
      ],
      rows: [
        [
          { type: 'text', value: 'Todo' },
          { type: 'number', value: 6 },
        ],
        [
          { type: 'text', value: 'Done' },
          { type: 'number', value: 3 },
        ],
        [
          { type: 'text', value: 'Blocked' },
          { type: 'number', value: 0.1 },
        ],
      ],
    };
    const prepared = prepareQueryChart(shares, 'pie', undefined, unknownNames);
    if (!prepared.data) throw new Error(prepared.error);
    const data = prepared.data;
    const rendered = render(() => <QueryChart data={data} />);
    const chart = rendered.getByRole('img', {
      name: 'Count by Status. Pie chart.',
    });
    const slices = chart.querySelectorAll('svg path[data-slice]');
    expect(slices.length).toBe(3);
    expect(
      Array.from(slices).map((slice) => slice.getAttribute('fill'))
    ).toEqual([
      'var(--color-blue)',
      'var(--color-orange)',
      'var(--color-teal)',
    ]);
    expect(
      Array.from(chart.querySelectorAll('svg text')).map(
        (label) => label.textContent
      )
    ).toEqual(['Todo6', 'Done3']);
    expect(rendered.getByText('Blocked')).toBeTruthy();
    rendered.unmount();
  });

  it('draws every value of a crowded grouped column chart in its own place', async () => {
    const names = ['A', 'B', 'C', 'D', 'E'];
    const crowded: QueryAnswer = {
      ...answer,
      columns: [
        { name: 'Day', kind: 'date' },
        ...names.map((name) => ({ name, kind: 'number' as const })),
      ],
      rows: Array.from({ length: 300 }, (_, day) => [
        {
          type: 'date',
          value: new Date(Date.UTC(2026, 0, day + 1)).toISOString(),
        },
        ...names.map((_, series) => ({
          type: 'number' as const,
          value: 1 + ((day + series) % 7),
        })),
      ]),
    };
    const prepared = prepareQueryChart(
      crowded,
      'bar',
      { x: 'Day', y: names },
      unknownNames
    );
    if (!prepared.data) throw new Error(prepared.error);
    const data = prepared.data;
    const chart = render(() => <QueryChart data={data} />);
    await waitFor(() =>
      expect(
        chart.container.querySelectorAll('svg g[aria-label="rule"] line').length
      ).toBeGreaterThan(0)
    );
    const rules = Array.from(
      chart.container.querySelectorAll('svg g[aria-label="rule"] line')
    ).filter((line) => line.getAttribute('y1') !== line.getAttribute('y2'));
    expect(rules.length).toBe(1500);
    const places = new Set(
      rules.map(
        (line) =>
          `${line.closest('g[transform]')?.getAttribute('transform')} ${line.getAttribute('x1')}`
      )
    );
    expect(places.size).toBe(1500);
    chart.unmount();
  });

  it('stacks crowded stacked columns end to end and draws zeroes flat', async () => {
    // 120 days leave each column under 3px at the test's 346px width.
    const days = (signups: number, churn: number): QueryAnswer => ({
      ...answer,
      rows: Array.from({ length: 120 }, (_, day) => [
        {
          type: 'date',
          value: new Date(Date.UTC(2026, 0, day + 1)).toISOString(),
        },
        { type: 'number', value: signups },
        { type: 'number', value: churn },
      ]),
    });
    const drawnRules = async (answer: QueryAnswer, stack: boolean) => {
      const prepared = prepareQueryChart(
        answer,
        'bar',
        { x: 'Day', y: ['Signups', 'Churn'], stack },
        unknownNames
      );
      if (!prepared.data) throw new Error(prepared.error);
      const data = prepared.data;
      const chart = render(() => <QueryChart data={data} />);
      const lines = () =>
        Array.from(
          chart.container.querySelectorAll('svg g[aria-label="rule"] line')
        ).filter((line) => line.getAttribute('x1') === line.getAttribute('x2'));
      await waitFor(() => expect(lines().length).toBeGreaterThan(0));
      const rules = lines().map((line) => {
        const ends = [
          Number(line.getAttribute('y1')),
          Number(line.getAttribute('y2')),
        ];
        return {
          x: line.getAttribute('x1'),
          top: Math.min(...ends),
          bottom: Math.max(...ends),
        };
      });
      chart.unmount();
      return rules;
    };

    const stacked = await drawnRules(days(1, 2), true);
    expect(stacked.length).toBe(240);
    const columns = Map.groupBy(stacked, (rule) => rule.x);
    expect(columns.size).toBe(120);
    const tops = new Set<number>();
    for (const rules of columns.values()) {
      const [lower, upper] = rules.toSorted((a, b) => b.bottom - a.bottom);
      expect(upper.bottom).toBeCloseTo(lower.top);
      expect(upper.top).toBeLessThan(upper.bottom);
      tops.add(upper.top);
    }
    // Every column reaches the same total of 3.
    expect(tops.size).toBe(1);

    const zeroes = await drawnRules(days(0, 0), false);
    expect(zeroes.length).toBe(240);
    expect(zeroes.every((rule) => rule.top === rule.bottom)).toBe(true);
  });
});
