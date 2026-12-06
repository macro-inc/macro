import type { ChartDataRanges, ChartDataSource } from '@core/pptx-engine/types';
import { Telemetry } from '@macro-inc/observability';
import type {
  ChartSheetEdit,
  ChartSheetSource,
} from '../context/chart-sheet-source';

/**
 * The chart's embedded workbook as a {@link ChartSheetSource}: read from the
 * deck, decoded in the spreadsheet's xlsx worker, and written back cell by
 * cell through `setChartCells`, all in one undo step.
 */
export function embeddedChartSheet(options: {
  data: ChartDataSource;
  embeddedBytes: (part: string) => Promise<Uint8Array>;
  commit: (edit: ChartSheetEdit) => Promise<unknown>;
  finish: () => void;
  undoStructure: (before: ChartDataRanges, steps: number) => Promise<void>;
  redoStructure: () => Promise<boolean>;
}): ChartSheetSource {
  return {
    load: (signal) =>
      Telemetry.span('pptx.chart_data.open', async (span) => {
        span.setAttr('pptx.chart.series', options.data.ranges.series.length);
        // The xlsx reader loads with the grid, not with the editor.
        const [bytes, { importWorkbookFile }] = await Promise.all([
          options.embeddedBytes(options.data.workbook),
          import('../../block-spreadsheet/primitives/workbook-file-client'),
        ]);
        span.setAttr('pptx.chart.workbook_bytes', bytes.byteLength);
        const workbook = await importWorkbookFile(bytes, signal);
        span.setAttr('pptx.chart.workbook_sheets', workbook.sheets.length);
        return {
          workbook,
          sheet: options.data.sheet,
          ranges: options.data.ranges,
        };
      }),
    commit: (edit) =>
      Telemetry.span('pptx.chart_data.commit', async (span) => {
        span.setAttr('pptx.chart.cells', edit.cells.length);
        span.setAttr('pptx.chart.ranges_moved', !!edit.ranges);
        await options.commit(edit);
      }),
    finish: options.finish,
    undoStructure: (before, steps) =>
      Telemetry.span('pptx.chart_data.undo_structure', async (span) => {
        span.setAttr('pptx.chart.undo_steps', steps);
        await options.undoStructure(before, steps);
      }),
    redoStructure: options.redoStructure,
  };
}
