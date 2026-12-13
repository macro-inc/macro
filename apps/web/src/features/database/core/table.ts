import { inEnglish } from '@app/lib/i18n';
import { markdownToPlainText } from '@macro-inc/lexical-core/utils/parsers';
import {
  formatBoolean,
  formatDate,
  formatNumber,
  formatTimeRange,
  UNTRANSLATED_LOCALE,
} from '@property/utils/formatting';
import { fromCellDate } from './cell-date';
import { cellTimeRange } from './cell-date-range';
import type {
  DatabaseColumnType,
  DatabaseEntityType,
} from './column-inference';
import { relatedRowIds } from './database-relations';
import {
  type DatabaseCellValue,
  type DatabaseViewColumn,
  isOptionColumn,
} from './database-view';

const monetaryFormat = new Intl.NumberFormat(undefined, {
  maximumFractionDigits: 6,
});

export type DatabaseRow = {
  rowId: string;
  cells: Record<string, DatabaseCellValue>;
};

export const TABLE_PREVIEW_ROW_HEIGHT = 36;

/** Keep the new-row draft and any in-progress edit reachable in a record preview. */
export function tablePreviewRows(
  rows: DatabaseRow[],
  maxRecords: number,
  isUnsaved: (rowId: string) => boolean,
  editingRowId: string | undefined
): DatabaseRow[] {
  const visible: DatabaseRow[] = [];
  let records = 0;
  let lastRecord = -1;
  for (const row of rows) {
    if (isUnsaved(row.rowId)) {
      visible.push(row);
    } else if (records < maxRecords) {
      lastRecord = visible.length;
      visible.push(row);
      records++;
    } else if (row.rowId === editingRowId && lastRecord >= 0) {
      visible.splice(lastRecord, 1);
      visible.push(row);
    }
  }
  return visible;
}

export type DatabaseRowMutation =
  | { kind: 'clear'; rowIds: string[]; columnIds: string[] }
  | {
      kind: 'cell';
      rowId: string;
      columnId: string;
      value: DatabaseCellValue;
      columnTypes?: Record<string, DatabaseColumnType>;
    }
  | {
      kind: 'create';
      values: Record<string, DatabaseCellValue>;
      columnTypes?: Record<string, DatabaseColumnType>;
    }
  | { kind: 'delete'; rowId: string };

export function rowValue(
  row: DatabaseRow,
  columnId: string
): DatabaseCellValue {
  return row.cells[columnId] ?? null;
}

/** Name rows by their primary reference, or by the first column otherwise. */
export function titleColumn(columns: readonly DatabaseViewColumn[]) {
  return columns.find((column) => column.primary) ?? columns[0];
}

/** A row's name as `column` holds it, or `Unnamed` when it holds nothing. */
export function cellTitle(
  row: DatabaseRow,
  column: DatabaseViewColumn | undefined
) {
  if (!column) return 'Unnamed';
  const value = rowValue(row, column.id);
  if (value === null || value === '') return 'Unnamed';
  if (column.dataType === 'ENTITY' && !column.relation) return 'Linked record';
  return formatCellValue(column, value, row.cells) || 'Unnamed';
}

/** The one entity `column` names the row by, which only its host can name. */
export function cellMention(
  row: DatabaseRow,
  column: DatabaseViewColumn | undefined
): { id: string; entityType: DatabaseEntityType } | undefined {
  if (
    !column?.specificEntityType ||
    column.dataType !== 'ENTITY' ||
    column.isMultiSelect
  )
    return undefined;

  const value = rowValue(row, column.id);
  if (value === null || value === '') return undefined;
  return { id: String(value), entityType: column.specificEntityType };
}

export function rowTitle(
  row: DatabaseRow,
  columns: readonly DatabaseViewColumn[]
) {
  return cellTitle(row, titleColumn(columns));
}

/** Whether a typed title can be written into `column` as it is. */
export function isWritableText(
  column: DatabaseViewColumn | undefined
): column is DatabaseViewColumn {
  return (
    !!column?.writable &&
    column.dataType === 'STRING' &&
    !column.isMultiSelect &&
    !column.relation
  );
}

export function canEditCell(column: DatabaseViewColumn): boolean {
  if (column.relation) return column.writable;
  return (
    column.writable &&
    (!column.isMultiSelect || isOptionColumn(column)) &&
    [
      'STRING',
      'NUMBER',
      'BOOLEAN',
      'DATE',
      'DATE_RANGE',
      'LINK',
      'SELECT_STRING',
      'SELECT_NUMBER',
      'TAG',
      'ENTITY',
    ].includes(column.dataType)
  );
}

/** Row context supplies monetary denominations; standalone values remain numbers. */
export function formatCellValue(
  column: DatabaseViewColumn,
  value: DatabaseCellValue,
  cells?: Record<string, DatabaseCellValue>
): string {
  if (value === null || value === '') return '';
  if (column.relation)
    return relatedRowIds(value)
      .map((id) => column.relation?.labels?.[id] ?? 'Unavailable record')
      .join(', ');
  if (column.dataType === 'BOOLEAN')
    return inEnglish(() => formatBoolean(Boolean(value)));
  if (column.isMultiSelect) {
    try {
      const values: unknown = JSON.parse(String(value));
      if (Array.isArray(values)) return values.map(String).join(', ');
    } catch {
      // Not a JSON array: shown as the one value it is.
    }
  }
  if (column.dataType === 'STRING') return markdownToPlainText(String(value));
  if (column.dataType === 'DATE') {
    const date = fromCellDate(value);
    if (date) return formatDate(date, UNTRANSLATED_LOCALE);
  }
  if (column.dataType === 'DATE_RANGE') {
    const range = cellTimeRange(value);
    if (range) return formatTimeRange(range, UNTRANSLATED_LOCALE);
  }
  if (column.dataType === 'NUMBER' && typeof value === 'number') {
    if (column.percentage) return `${formatNumber(value * 100)}%`;
    if (column.currencyColumnId && cells) {
      const currency = cells[column.currencyColumnId] ?? 'USD';
      return `${currency} ${monetaryFormat.format(value)}`;
    }
    return formatNumber(value);
  }
  return String(value);
}

/** Transient cell edits are projected until their write and refresh complete. */
export function optimisticRows(
  rows: readonly DatabaseRow[],
  mutations: readonly DatabaseRowMutation[]
): DatabaseRow[] {
  return rows.flatMap((row) => {
    let cells = row.cells;
    for (const mutation of mutations) {
      if (mutation.kind === 'clear') {
        if (mutation.rowIds.includes(row.rowId))
          cells = {
            ...cells,
            ...Object.fromEntries(mutation.columnIds.map((id) => [id, null])),
          };
        continue;
      }
      if (mutation.kind === 'create' || mutation.rowId !== row.rowId) continue;
      if (mutation.kind === 'delete') return [];
      cells = { ...cells, [mutation.columnId]: mutation.value };
    }
    // An untouched row stays the same object, so the grid leaves it alone.
    return [cells === row.cells ? row : { ...row, cells }];
  });
}
