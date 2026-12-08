/**
 * Where the Edit Data grid reads and writes a chart's data. The grid edits
 * a workbook and hands back changed cells; the source decides where they
 * live. Today that is the chart's embedded workbook
 * (`queries/embedded-chart-sheet.ts`); a chart linked to a Macro
 * spreadsheet would be another source behind the same contract.
 */

import type { ChartCellEdit, ChartDataRanges } from '@core/pptx-engine/types';
import type { WorkbookFileData } from '../../block-spreadsheet/core/workbook-file-types';

/** A chart's workbook as the grid opens it. */
export interface ChartSheetSnapshot {
  workbook: WorkbookFileData;
  /** The sheet the chart reads. */
  sheet: string;
  /** The cells the chart reads on that sheet. */
  ranges: ChartDataRanges;
}

/** One change the grid made: cells written and, when the chart's data moved
 * (a series or category added or removed), its new ranges. */
export interface ChartSheetEdit {
  cells: ChartCellEdit[];
  ranges?: ChartDataRanges;
}

export interface ChartSheetSource {
  /** Reads the chart's workbook. */
  load: (signal: AbortSignal) => Promise<ChartSheetSnapshot>;
  /** Writes a change; the chart redraws from the cells. */
  commit: (edit: ChartSheetEdit) => Promise<void>;
  /** Ends the edit's undo step: the grid closed, or a row or column change
   * is about to commit or just did, which is its own step. */
  finish: () => void;
  /**
   * Undoes a row or column change through the presentation's history, so a
   * series it removed comes back as it was (plot, formatting), not as a
   * copy: steps back until the chart reads `before` again, at most `steps`
   * steps. The grid opens again on what the chart then holds.
   */
  undoStructure: (before: ChartDataRanges, steps: number) => Promise<void>;
  /** Redoes the change {@link undoStructure} undid, when nothing came between. */
  redoStructure: () => Promise<boolean>;
}
