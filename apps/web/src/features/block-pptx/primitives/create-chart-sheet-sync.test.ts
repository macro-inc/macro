import type { ChartDataRanges } from '@core/pptx-engine/types';
import { batch, createRoot, createSignal } from 'solid-js';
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

/** Lets queued commits run: each takes a few microtasks. */
async function drain() {
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

const OPENED: Record<string, SheetCell> = {
  B2: number(1),
  B3: number(2),
};

function setup(
  commit: (edit: ChartSheetEdit) => Promise<void>,
  settledAtFirst = true,
  isolate?: () => void
) {
  const [cells, setCells] = createSignal<Record<string, SheetCell>>(OPENED);
  const [settled, setSettled] = createSignal(settledAtFirst);
  const sync = createRoot(() =>
    createChartSheetSync({
      cells,
      opened: OPENED,
      settled,
      ranges: RANGES,
      commit,
      isolate,
    })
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
    await drain();
    setCells({ B2: number(5), B3: number(2) });
    await drain();
    expect(sync.error()).toBe('The chart did not update.');

    fail = false;
    sync.retry();
    await drain();
    expect(sent).toHaveLength(2);
    expect(sent[1].cells).toEqual(sent[0].cells);
    expect(sync.error()).toBeUndefined();
  });

  it('waits for the sheet to settle before sending', async () => {
    const sent: ChartSheetEdit[] = [];
    const { setCells, setSettled } = setup(async (edit) => {
      sent.push(edit);
    });
    await drain();
    setSettled(false);
    setCells({ B2: number(5), B3: number(2) });
    await drain();
    expect(sent).toHaveLength(0);
    setSettled(true);
    await drain();
    expect(sent).toHaveLength(1);
  });

  it('commits a row or column change as an undo step of its own', async () => {
    const steps: string[] = [];
    const { sync, setCells } = setup(
      async () => {
        steps.push('commit');
      },
      true,
      () => steps.push('break')
    );
    await drain();
    // A row inserted above row 3 moves B3 to B4.
    const change = {
      axis: 'row' as const,
      index: 2,
      count: 1,
      kind: 'insert' as const,
    };
    const moved = sync.shifted(change);
    if (!moved) throw new Error('The insert left no series.');
    // The panel moves the cells and the ranges in one batch.
    batch(() => {
      setCells({ B2: number(1), B4: number(2) });
      sync.moveTo(moved, change);
    });
    await drain();
    expect(steps).toEqual(['break', 'commit', 'break']);
    expect(sync.commitsSinceStructure()).toBe(0);

    setCells({ B2: number(5), B4: number(2) });
    await drain();
    expect(steps).toEqual(['break', 'commit', 'break', 'commit']);
    expect(sync.commitsSinceStructure()).toBe(1);
  });

  it('sends cells typed before the first calculation settles', async () => {
    const sent: ChartSheetEdit[] = [];
    const { setCells, setSettled } = setup(async (edit) => {
      sent.push(edit);
    }, false);
    setCells({ B2: number(5), B3: number(2) });
    setSettled(true);
    await drain();
    expect(sent.map((edit) => edit.cells)).toEqual([
      [{ cell: 'B2', value: { type: 'number', value: 5 } }],
    ]);
  });

  it('names each existing series in the ranges it sends', async () => {
    const sent: ChartSheetEdit[] = [];
    const { sync, setCells } = setup(async (edit) => {
      sent.push(edit);
    });
    await drain();
    // A name in the next column adds a series.
    setCells({ B2: number(1), B3: number(2), C1: { source: 'New' } });
    await drain();
    expect(sent[0].ranges?.series).toEqual([
      { name: 'B1', values: 'B2:B3', series: 0 },
      { name: 'C1', values: 'C2:C3' },
    ]);
    // Once committed, the new series is the chart's second.
    expect(sync.ranges().series[1].series).toBe(1);
  });
});
