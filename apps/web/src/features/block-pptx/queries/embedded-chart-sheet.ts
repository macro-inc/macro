import type { ChartDataSource } from '@core/pptx-engine/types';
import { importWorkbookFile } from '../../block-spreadsheet/primitives/workbook-file-client';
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
}): ChartSheetSource {
  return {
    load: async (signal) => {
      const bytes = await options.embeddedBytes(options.data.workbook);
      const workbook = await importWorkbookFile(bytes, signal);
      return {
        workbook,
        sheet: options.data.sheet,
        ranges: options.data.ranges,
      };
    },
    commit: async (edit) => {
      await options.commit(edit);
    },
    finish: options.finish,
  };
}
