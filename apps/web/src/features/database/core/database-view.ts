import type { Formula } from '@core/database-sql/generated/types';
import type { DataType } from '@service-storage/generated/schemas/dataType';
import type { DatabaseEntityType } from './column-inference';
import { relatedRowIds } from './database-relations';

export type DatabaseCellValue = string | number | null;

/** A select or tag option: its id, the label cells hold, and its stored colour. */
export type DatabaseOption = {
  id: string;
  label: string;
  color: string | null;
};

/** Live availability of an entity-property column's target property definition. */
export type EntityPropertyTargetStatus = 'available' | 'restricted' | 'deleted';

/** A live read-only projection of a property from the entity referenced by another column. */
export type DatabaseEntityPropertyColumn = {
  sourceColumnId: string;
  targetPropertyId: string;
  targetStatus: EntityPropertyTargetStatus;
  /** Live display name of the target property when accessible, for header tooltips. */
  targetPropertyName?: string;
};

/** A table column as the grid draws it, named by its placement id. */
export type DatabaseViewColumn = {
  id: string;
  name: string;
  dataType: DataType;
  isMultiSelect: boolean;
  options: DatabaseOption[];
  writable: boolean;
  /** A monetary value takes its denomination from this row column. */
  currencyColumnId?: string;
  /** Host-owned options cannot be added, renamed or deleted. */
  fixedOptions?: boolean;
  /** Value a new row starts with, also enforced by its host. */
  defaultValue?: DatabaseCellValue;
  /** The preferred field for record titles and initial focus. */
  primary?: boolean;
  specificEntityType?: DatabaseEntityType | null;
  /** A new, empty Text column may adopt the type of its first entry. */
  inferType?: boolean;
  /** Whether a row may omit this cell. Defaults to true for legacy sources. */
  nullable?: boolean;
  /** Schema actions reserved by the feature using this column. */
  protections?: ('delete' | 'change_type')[];
  /** The column's definition is used beyond this database, so its options change everywhere. */
  sharedOutsideDatabase?: boolean;
  /** A derived column's formula: its cells are computed, and nothing writes them. */
  formula?: Formula;
  /** A number shown as a percent: 0.25 displays as 25%. */
  percentage?: boolean;
  /** A live read-only projection of a property on the entity in another column. */
  entityProperty?: DatabaseEntityPropertyColumn;
  /** A relationship points to rows in a table, independently of the property's scalar type. */
  relation?: {
    databaseId: string;
    tableId: string;
    labels?: Record<string, string>;
  };
};

/** The option a cell holds under `label`. */
export function optionOf(
  column: DatabaseViewColumn,
  label: string
): DatabaseOption | undefined {
  return column.options.find((option) => option.label === label);
}

/** A select or tag column: its cells hold labels from the column's options. */
export function isOptionColumn(
  column: Pick<DatabaseViewColumn, 'dataType' | 'relation'>
): boolean {
  return (
    !column.relation &&
    (column.dataType === 'SELECT_STRING' ||
      column.dataType === 'SELECT_NUMBER' ||
      column.dataType === 'TAG')
  );
}

/** A single-person column: its cells name at most one person. */
export function isPersonColumn(column: DatabaseViewColumn): boolean {
  return (
    !column.relation &&
    !column.isMultiSelect &&
    column.dataType === 'ENTITY' &&
    column.specificEntityType === 'USER'
  );
}

/** A board groups by a single select or a single person, so each card has one lane. */
export function isBoardGroupColumn(column: DatabaseViewColumn): boolean {
  if (column.entityProperty) return false;
  return (
    isPersonColumn(column) ||
    (!column.relation &&
      !column.isMultiSelect &&
      (column.dataType === 'SELECT_STRING' ||
        column.dataType === 'SELECT_NUMBER'))
  );
}

export function databaseCellValues(
  value: DatabaseCellValue,
  column: DatabaseViewColumn
): DatabaseCellValue[] {
  if (column.relation)
    return relatedRowIds(value).map(
      (id) => column.relation?.labels?.[id] ?? 'Unavailable record'
    );
  if (column.isMultiSelect && typeof value === 'string') {
    try {
      const parsed: unknown = JSON.parse(value);
      if (Array.isArray(parsed))
        return parsed.filter(
          (item): item is DatabaseCellValue =>
            item === null ||
            typeof item === 'string' ||
            typeof item === 'number'
        );
    } catch {
      // Not a JSON array: shown as the one value it is.
    }
  }
  return [value];
}

export type CellMentionOpener<T = unknown> = {
  open: T | undefined;
  shiftOpens: boolean;
};

/**
 * Picks the mention opener for a cell and whether Shift-clicking it opens a
 * split instead of extending table range selection. Document and project
 * openers keep range selection; only a host-supplied title opener opts into
 * Shift-opening.
 */
export function resolveCellMentionOpener<T>(
  column: Pick<DatabaseViewColumn, 'specificEntityType'>,
  isTitle: boolean,
  openers: {
    document?: T;
    project?: T;
    databaseRow?: T;
    title?: T;
  }
): CellMentionOpener<T> {
  if (column.specificEntityType === 'DOCUMENT' && openers.document)
    return { open: openers.document, shiftOpens: false };
  if (column.specificEntityType === 'INITIATIVE' && openers.project)
    return { open: openers.project, shiftOpens: false };
  if (column.specificEntityType === 'DATABASE_ROW' && openers.databaseRow)
    return { open: openers.databaseRow, shiftOpens: false };
  if (isTitle && openers.title)
    return { open: openers.title, shiftOpens: true };
  return { open: undefined, shiftOpens: false };
}
