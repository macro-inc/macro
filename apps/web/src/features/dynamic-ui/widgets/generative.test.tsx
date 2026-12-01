import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { GenerativeUiFlag } from '../context/generative-ui';
import { Render } from '../render';
import type { Widget } from '../view';
import { factLabels } from './Comparison';
import { deltaTone } from './Stats';

afterEach(cleanup);

// The test DOM has no layout, so nothing resizes.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const TABLE: Widget = {
  type: 'table',
  title: 'Top accounts',
  summary: 'Largest accounts by ARR.',
  columns: [
    { label: 'Account' },
    {
      label: 'ARR',
      format: { style: 'currency', currency: 'USD', decimals: 0 },
    },
  ],
  rows: [
    ['Northwind', 186000],
    ['Halcyon', null],
  ],
};

describe('a generative widget', () => {
  it('draws only with the flag on', () => {
    const view = render(() => (
      <GenerativeUiFlag enabled>
        <Render node={TABLE} />
      </GenerativeUiFlag>
    ));
    expect(view.getByRole('columnheader', { name: 'ARR' })).toBeTruthy();
    expect(view.getByRole('cell', { name: '$186,000' })).toBeTruthy();
    expect(view.getByRole('cell', { name: '—' })).toBeTruthy();
  });

  it('is its summary with the flag off, or nothing without one', () => {
    const off = render(() => (
      <GenerativeUiFlag enabled={false}>
        <Render node={TABLE} />
        <Render node={{ type: 'callout', tone: 'tip', markdown: 'Hidden' }} />
      </GenerativeUiFlag>
    ));
    expect(off.container.textContent).toBe('Largest accounts by ARR.');
    expect(off.queryByRole('table')).toBeNull();
  });

  it('reads the flag as off outside the app', () => {
    const view = render(() => <Render node={TABLE} />);
    expect(view.queryByRole('table')).toBeNull();
  });
});

describe('stats', () => {
  it('colours a change by whether it is good news', () => {
    expect(deltaTone({ value: 0.08, better: 'up' })).toBe('good');
    expect(deltaTone({ value: -0.004, better: 'down' })).toBe('good');
    expect(deltaTone({ value: 3, better: 'down' })).toBe('bad');
    expect(deltaTone({ value: 3 })).toBe('good');
    expect(deltaTone({ value: null, better: 'up' })).toBe('neutral');
    expect(deltaTone({ value: 0, better: 'up' })).toBe('neutral');
  });
});

describe('comparison', () => {
  it('lines up every fact label in first-seen order', () => {
    expect(
      factLabels([
        { name: 'A', facts: [{ label: 'Cost', value: '1' }] },
        {
          name: 'B',
          facts: [
            { label: 'Latency', value: '2' },
            { label: 'Cost', value: '3' },
          ],
        },
      ])
    ).toEqual(['Cost', 'Latency']);
  });
});
