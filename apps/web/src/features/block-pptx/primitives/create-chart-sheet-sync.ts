import type { ChartDataRanges } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { parseCellAddress } from '@macro-inc/spreadsheet/spreadsheet-document';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';
import type { ChartSheetEdit } from '../context/chart-sheet-source';
import {
  type AxisChange,
  chartCellEdits,
  growRanges,
  type SheetCell,
  sameRanges,
  shiftRanges,
} from '../core/chart-sheet';

/**
 * Keeps a chart in step with its data grid, as PowerPoint's Edit Data does:
 * once the sheet has calculated, every change to it (typed values and the
 * formula results that follow) is sent as changed cells, and the chart's
 * ranges grow when a value is written just past them. One commit runs at a
 * time; changes made meanwhile go in the next.
 */
export function createChartSheetSync(options: {
  /** The data sheet's cells with their calculated results. */
  cells: Accessor<Record<string, SheetCell>>;
  /** Whether the sheet has its first results and is not recalculating. */
  settled: Accessor<boolean>;
  ranges: ChartDataRanges;
  commit: (edit: ChartSheetEdit) => Promise<void>;
}) {
  const [ranges, setRanges] = createSignal(options.ranges);
  const [error, setError] = createSignal<string>();
  const [saving, setSaving] = createSignal(false);
  let sent: Record<string, SheetCell> | undefined;
  let committed = options.ranges;
  let again = false;

  async function flush() {
    if (!sent) return;
    if (saving()) {
      again = true;
      return;
    }
    setSaving(true);
    try {
      do {
        again = false;
        const current = options.cells();
        const cells = chartCellEdits(sent, current);
        let next = ranges();
        for (const edit of cells) {
          const at = parseCellAddress(edit.cell);
          if (at && edit.value.type !== 'empty') next = growRanges(next, at);
        }
        const moved = !sameRanges(next, committed);
        if (cells.length === 0 && !moved) continue;
        await options.commit({ cells, ...(moved ? { ranges: next } : {}) });
        sent = current;
        committed = next;
        setRanges(next);
        setError(undefined);
      } while (again);
    } catch (reason) {
      setError(
        reason instanceof Error ? reason.message : 'The chart did not update.'
      );
    } finally {
      setSaving(false);
    }
  }

  createEffect(
    on([options.settled, options.cells, ranges], ([settled]) => {
      if (!settled) return;
      // The first settled state is the chart's own data: nothing to send.
      if (!sent) {
        sent = options.cells();
        return;
      }
      fireAndForget(flush(), 'pptx-chart-data');
    })
  );

  return {
    ranges,
    error,
    saving,
    /**
     * The ranges after rows or columns are inserted or deleted, or
     * `undefined` when the change would leave the chart no series. Apply it
     * with {@link moveTo} in the same batch as the change itself, so one
     * commit carries the moved cells and the ranges that read them.
     */
    shifted: (change: AxisChange) => shiftRanges(ranges(), change),
    moveTo: (next: ChartDataRanges) => setRanges(next),
  };
}
