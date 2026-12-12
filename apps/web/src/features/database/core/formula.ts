/**
 * Derived columns in the editor: the engine reads and renders their formulas
 * against a catalog of the one table, built from the columns the grid has, so
 * every host that draws columns can edit formulas.
 */

import type {
  Catalog,
  ColumnKind,
  Formula,
  FormulaReading,
} from '@core/database-sql/generated/types';
import { loadDatabaseSqlWasm } from '@core/database-sql/wasm-module';
import { match, P } from 'ts-pattern';
import type { DatabaseViewColumn } from './database-view';

/** A table's formulas, read and rendered by the engine once it has loaded. */
export type FormulaTools = {
  /** What `text` reads as for the derived column `own`, or a new one. */
  read(text: string, own?: string): FormulaReading;
  /** `formula` as users write it, with the current column names. */
  render(formula: Formula): string;
};

/** The engine's formula tools for `columns` of `tableId`, loading it on first use. */
export async function loadFormulaTools(
  tableId: string,
  columns: readonly DatabaseViewColumn[]
): Promise<FormulaTools> {
  const wasm = await loadDatabaseSqlWasm();
  const catalog = formulaCatalog(tableId, columns);
  return {
    read: (text, own) => wasm.readFormula(catalog, tableId, own, text),
    render: (formula) => wasm.renderFormula(catalog, tableId, formula),
  };
}

/** The columns a formula can use: numbers, dates and other derived columns, never date ranges or entity properties. */
export function formulaInputs(
  columns: readonly DatabaseViewColumn[],
  own?: string
): DatabaseViewColumn[] {
  return columns.filter(
    (column) =>
      column.id !== own &&
      !column.relation &&
      !column.entityProperty &&
      (column.dataType === 'NUMBER' || column.dataType === 'DATE')
  );
}

/**
 * A catalog holding only this table. Formulas name columns by placement, so
 * the placement stands in for the definition too.
 */
export function formulaCatalog(
  tableId: string,
  columns: readonly DatabaseViewColumn[]
): Catalog {
  return {
    tables: [
      {
        id: tableId,
        databaseId: tableId,
        database: '',
        name: '',
        columns: columns.map((column) => ({
          id: column.id,
          placement: column.id,
          name: column.name,
          kind: engineKind(column),
          ...(column.formula ? { formula: column.formula } : {}),
          ...(column.entityProperty ? { readOnly: true } : {}),
        })),
      },
    ],
  };
}

function engineKind(column: DatabaseViewColumn): ColumnKind {
  if (column.relation)
    return { kind: 'entity', multi: true, target: 'DATABASE_ROW' };
  return match(column.dataType)
    .returnType<ColumnKind>()
    .with('STRING', () => ({ kind: 'text' }))
    .with('NUMBER', () => ({ kind: 'number' }))
    .with('BOOLEAN', () => ({ kind: 'boolean' }))
    .with('DATE', () => ({ kind: 'date' }))
    .with('DATE_RANGE', () => ({ kind: 'dateRange' }))
    .with('LINK', () => ({ kind: 'link' }))
    .with(P.union('SELECT_STRING', 'SELECT_NUMBER', 'TAG'), () => ({
      kind: 'select',
      multi: column.isMultiSelect,
      options: [],
    }))
    .with('ENTITY', () => ({
      kind: 'entity',
      multi: column.isMultiSelect,
      target: column.specificEntityType ?? 'USER',
    }))
    .exhaustive(() => ({ kind: 'text' }));
}

/** Columns the name being typed at the caret could mean, and where it starts. */
export type FormulaCompletion = {
  /** Where the partial name starts, its `{` included. */
  start: number;
  matches: DatabaseViewColumn[];
};

/**
 * The columns matching the name typed just before `caret`: a word, or
 * anything after an unclosed `{`. Names starting with it come first, then
 * names containing it. Nothing is offered once the name is complete.
 */
export function formulaCompletion(
  text: string,
  caret: number,
  columns: readonly DatabaseViewColumn[]
): FormulaCompletion | undefined {
  const before = text.slice(0, caret);
  const braced = /\{([^{}]*)$/.exec(before);
  const word = braced ? undefined : /[\p{L}_][\p{L}\p{N}_]*$/u.exec(before);
  const found = braced ?? word;
  if (!found) return undefined;
  const query = (braced ? braced[1] : found[0]).trim().toLocaleLowerCase();
  if (!braced && !query) return undefined;
  const named = (column: DatabaseViewColumn) => column.name.toLocaleLowerCase();
  if (!braced && columns.some((column) => named(column) === query))
    return undefined;
  const matches = [
    ...columns.filter((column) => named(column).startsWith(query)),
    ...columns.filter(
      (column) =>
        !named(column).startsWith(query) && named(column).includes(query)
    ),
  ];
  return matches.length ? { start: found.index, matches } : undefined;
}
