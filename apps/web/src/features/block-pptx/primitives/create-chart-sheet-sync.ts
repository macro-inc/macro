import type { ChartDataRanges } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, createEffect, createSignal, on } from 'solid-js';
import type { ChartSheetEdit } from '../context/chart-sheet-source';
import {
  type AxisChange,
  chartCellEdits,
  numberSeries,
  rangesAfterChange,
  type SheetCell,
  sameRanges,
  shiftRanges,
} from '../core/chart-sheet';

/** A row or column change the ranges followed, numbered in order;
 * without `change` the ranges were restored whole (Undo or Redo). */
interface Move {
  seq: number;
  change?: AxisChange;
}

/**
 * Keeps a chart in step with its data grid, as PowerPoint's Edit Data does:
 * once the sheet has calculated, every change to it (typed values and the
 * formula results that follow) is sent as changed cells, and the chart's
 * ranges grow when a value is written just past them. One commit runs at a
 * time; changes made meanwhile go in the next. A failed commit leaves its
 * changes unsent, for {@link retry} or the next change.
 */
export function createChartSheetSync(options: {
  /** The data sheet's cells with their calculated results. */
  cells: Accessor<Record<string, SheetCell>>;
  /** The cells as the workbook was opened, before any results: what the
   * chart holds, for edits made before the first calculation settles. */
  opened: Record<string, SheetCell>;
  /** Whether the sheet has its first results and is not recalculating. */
  settled: Accessor<boolean>;
  ranges: ChartDataRanges;
  commit: (edit: ChartSheetEdit) => Promise<void>;
  /** Ends the current undo step: called around a commit that carries a row
   * or column change, so that change is a step of its own. */
  isolate?: () => void;
}) {
  // Each series names the chart series it is, so removing one keeps the
  // others on their plots.
  const [ranges, setRanges] = createSignal(numberSeries(options.ranges));
  const [error, setError] = createSignal<string>();
  const [saving, setSaving] = createSignal(false);
  // The cells the chart reads as of the last commit (at first, the first
  // settled state: the chart's own data).
  const [sent, setSent] = createSignal<Record<string, SheetCell>>();
  let committed = ranges();
  let again = false;
  // Moves since the last commit: their cells moved, they weren't typed.
  let moves: Move[] = [];
  let nextSeq = 0;
  // Commits since the last one that carried a row or column change.
  let sinceStructure = 0;
  // Stopped for good: the grid is about to open again.
  let halted = false;

  async function flush() {
    if (!sent() || halted) return;
    if (saving()) {
      again = true;
      return;
    }
    setSaving(true);
    try {
      do {
        again = false;
        // Busy again: the next settled state flushes what is left.
        if (!options.settled() || halted) break;
        const before = sent();
        if (!before) break;
        const current = options.cells();
        const base = ranges();
        const seen = moves.at(-1)?.seq;
        const cells = chartCellEdits(before, current);
        // Cells moved by an inserted or deleted row or column are not typed:
        // the ranges already moved with them.
        const next =
          seen !== undefined ? base : rangesAfterChange(base, before, current);
        const rangesChanged = !sameRanges(next, committed);
        if (cells.length === 0 && !rangesChanged) {
          moves = moves.filter((m) => seen === undefined || m.seq > seen);
          continue;
        }
        const structural = moves.some(
          (m) => m.change && seen !== undefined && m.seq <= seen
        );
        if (structural) options.isolate?.();
        await options.commit({
          cells,
          ...(rangesChanged ? { ranges: next } : {}),
        });
        if (structural) options.isolate?.();
        sinceStructure = structural ? 0 : sinceStructure + 1;
        setSent(current);
        // The chart now holds the series in this order.
        committed = numberSeries(next);
        // Rows or columns that moved meanwhile move the committed ranges
        // too, so a value typed past the data stays in them.
        const later = moves.filter((m) => seen === undefined || m.seq > seen);
        moves = later;
        if (ranges() === base) setRanges(committed);
        else if (later.every((m) => m.change)) {
          let moved: ChartDataRanges | undefined = committed;
          for (const m of later)
            moved = moved && m.change && shiftRanges(moved, m.change);
          if (moved) setRanges(moved);
        }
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
      // The first settled state is the chart's own data, unless cells were
      // typed before it: then the opened workbook is, and they are sent
      // (with the formula results that followed them).
      if (!sent()) {
        const current = options.cells();
        const typed = Object.keys({ ...options.opened, ...current }).some(
          (address) =>
            options.opened[address]?.source !== current[address]?.source
        );
        setSent(typed ? options.opened : current);
        if (!typed) return;
      }
      fireAndForget(flush(), 'pptx-chart-data');
    })
  );

  return {
    ranges,
    error,
    saving,
    /** Sends what a failed commit left unsent. */
    retry: () => fireAndForget(flush(), 'pptx-chart-data'),
    /**
     * The ranges after rows or columns are inserted or deleted, or
     * `undefined` when the change would leave the chart no series. Apply it
     * with {@link moveTo} in the same batch as the change itself, so one
     * commit carries the moved cells and the ranges that read them.
     */
    shifted: (change: AxisChange) => shiftRanges(ranges(), change),
    /** Commits since the last row or column change was committed. */
    commitsSinceStructure: () => sinceStructure,
    /** Stops sending for good (the grid is about to open again). */
    halt: () => {
      halted = true;
    },
    moveTo: (next: ChartDataRanges, change: AxisChange) => {
      moves.push({ seq: nextSeq++, change });
      setRanges(next);
    },
    /**
     * Ranges restored with the cells they read (undoing or redoing a row or
     * column change): the cells moved back, they weren't typed.
     */
    restore: (next: ChartDataRanges) => {
      if (sameRanges(next, ranges())) return;
      moves.push({ seq: nextSeq++ });
      // Series removed since may be back: the restored ranges match the
      // chart's series by position.
      setRanges({
        ...next,
        series: next.series.map((s) => ({ ...s, series: undefined })),
      });
    },
  };
}
