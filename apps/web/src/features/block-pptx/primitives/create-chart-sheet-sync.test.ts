import type { ChartDataRanges } from '@core/pptx-engine/types';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { ChartSheetEdit } from '../context/chart-sheet-source';
import type { SheetCell } from '../core/chart-sheet';
import { createChartSheetSync } from './create-chart-sheet-sync';

const RANGES: ChartDataRanges = {
  categories: 'A2:A3',
  series: [{ name: 'B1', values: 'B2:B3' }],
};

const number = (n: number): SheetCell => ({
  source: String(n),
  display: String(n),
  number: n,
});

const tick = () => new Promise((done) => setTimeout(done, 0));

function setup(commit: (edit: ChartSheetEdit) => Promise<void>) {
  const [cells, setCells] = createSignal<Record<string, SheetCell>>({
    B2: number(1),
    B3: number(2),
  });
  const [settled, setSettled] = createSignal(true);
  const sync = createRoot(() =>
    createChartSheetSync({ cells, settled, ranges: RANGES, commit })
  );
  return { sync, setCells, setSettled };
}

describe('createChartSheetSync', () => {
  it('keeps a failed commit for Try again', async () => {
    const sent: ChartSheetEdit[] = [];
    let fail = true;
    const { sync, setCells } = setup(async (edit) => {
      sent.push(edit);
      if (fail) throw new Error('The chart did not update.');
    });
    await tick();
    expect(sync.ready()).toBe(true);
    setCells({ B2: number(5), B3: number(2) });
    await tick();
    expect(sync.error()).toBe('The chart did not update.');

    fail = false;
    sync.retry();
    await tick();
    expect(sent).toHaveLength(2);
    expect(sent[1].cells).toEqual(sent[0].cells);
    expect(sync.error()).toBeUndefined();
  });

  it('waits for the sheet to settle before sending', async () => {
    const sent: ChartSheetEdit[] = [];
    const { setCells, setSettled } = setup(async (edit) => {
      sent.push(edit);
    });
    await tick();
    setSettled(false);
    setCells({ B2: number(5), B3: number(2) });
    await tick();
    expect(sent).toHaveLength(0);
    setSettled(true);
    await tick();
    expect(sent).toHaveLength(1);
  });

  it('names each existing series in the ranges it sends', async () => {
    const sent: ChartSheetEdit[] = [];
    const { sync, setCells } = setup(async (edit) => {
      sent.push(edit);
    });
    await tick();
    // A name in the next column adds a series.
    setCells({ B2: number(1), B3: number(2), C1: { source: 'New' } });
    await tick();
    expect(sent[0].ranges?.series).toEqual([
      { name: 'B1', values: 'B2:B3', series: 0 },
      { name: 'C1', values: 'C2:C3' },
    ]);
    // Once committed, the new series is the chart's second.
    expect(sync.ranges().series[1].series).toBe(1);
  });
});
