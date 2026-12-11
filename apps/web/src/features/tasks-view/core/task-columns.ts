import type { ColumnSpec } from '@app/components/list/columns/column-layout';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyDefinitionDomain } from '@property/types';
import { isPickableProperty } from '@property/utils/pickable-property';

/** The host props that remove a built-in column from a task list. */
export type TaskColumnHostHides = {
  hideTaskProject?: boolean;
  hideTaskAssignees?: boolean;
};

/** One built-in column a person can show or hide. `hiddenBy` names the host prop that removes it. */
export type TaskBuiltinColumn = ColumnSpec & {
  defaultShown: boolean;
  hiddenBy?: keyof TaskColumnHostHides;
};

/**
 * Every built-in column, in the default order. A new column is one entry here
 * and one cell renderer. The row's indicator and title are fixed and never
 * listed.
 */
export const TASK_BUILTIN_COLUMNS = [
  {
    id: 'dueDate',
    label: 'Due date',
    defaultWidth: 144,
    minWidth: 64,
    defaultShown: true,
  },
  {
    id: 'initiative',
    label: 'Project',
    defaultWidth: 136,
    minWidth: 64,
    defaultShown: true,
    hiddenBy: 'hideTaskProject',
  },
  {
    id: 'assignees',
    label: 'Assignees',
    defaultWidth: 152,
    minWidth: 64,
    defaultShown: true,
    hiddenBy: 'hideTaskAssignees',
  },
  {
    id: 'timestamp',
    label: 'Updated',
    defaultWidth: 80,
    minWidth: 56,
    defaultShown: true,
  },
  {
    id: 'createdBy',
    label: 'Created by',
    defaultWidth: 96,
    // As wide as an unmodified list draws it, so its first resize leaves it be.
    minWidth: 32,
    defaultShown: true,
  },
] as const satisfies readonly TaskBuiltinColumn[];

export type TaskBuiltinColumnId = (typeof TASK_BUILTIN_COLUMNS)[number]['id'];

const PROPERTY_COLUMN_PREFIX = 'property:';

export type TaskPropertyColumnId = `${typeof PROPERTY_COLUMN_PREFIX}${string}`;
export type TaskColumnId = TaskBuiltinColumnId | TaskPropertyColumnId;

/** A column a task list offers: built-in, or one custom property. */
export type TaskColumn = ColumnSpec &
  (
    | { kind: 'builtin' }
    | { kind: 'property'; definition: PropertyDefinitionDomain }
  );

/** A column a task list has a renderer for: a custom property, or a built-in of `TASK_BUILTIN_COLUMNS`. */
export type TaskListColumn =
  | Extract<TaskColumn, { kind: 'property' }>
  | (Extract<TaskColumn, { kind: 'builtin' }> & { id: TaskBuiltinColumnId });

export function isTaskListColumn(column: TaskColumn): column is TaskListColumn {
  return (
    column.kind === 'property' ||
    TASK_BUILTIN_COLUMNS.some((builtin) => builtin.id === column.id)
  );
}

/** The column id of a custom property. */
export function taskPropertyColumnId(
  definitionId: string
): TaskPropertyColumnId {
  return `${PROPERTY_COLUMN_PREFIX}${definitionId}`;
}

export function isTaskPropertyColumnId(id: string): id is TaskPropertyColumnId {
  return id.startsWith(PROPERTY_COLUMN_PREFIX);
}

/** The built-in columns a host offers, in registry order. */
export function taskBuiltinColumns(
  registry: readonly TaskBuiltinColumn[],
  host: TaskColumnHostHides
): TaskColumn[] {
  return registry
    .filter((column) => !(column.hiddenBy && host[column.hiddenBy]))
    .map((column) => ({
      kind: 'builtin',
      id: column.id,
      label: column.label,
      defaultWidth: column.defaultWidth,
      minWidth: column.minWidth,
    }));
}

/** The columns an unmodified list shows, in order. */
export function defaultTaskColumnIds(
  registry: readonly TaskBuiltinColumn[]
): string[] {
  return registry
    .filter((column) => column.defaultShown)
    .map((column) => column.id);
}

// A task row already draws these, beside the title or as a built-in column.
// The property pickers leave out Project themselves.
const ROW_DRAWN_PROPERTY_IDS: ReadonlySet<string> = new Set([
  SYSTEM_PROPERTY_IDS.STATUS,
  SYSTEM_PROPERTY_IDS.PRIORITY,
  SYSTEM_PROPERTY_IDS.DUE_DATE,
  SYSTEM_PROPERTY_IDS.ASSIGNEES,
  SYSTEM_PROPERTY_IDS.PARENT_TASK,
]);

const PROPERTY_COLUMN_DEFAULT_WIDTH = 144;
const PROPERTY_COLUMN_MIN_WIDTH = 64;

/** The custom property columns for a task's property definitions, by name. */
export function taskPropertyColumns(
  definitions: readonly PropertyDefinitionDomain[]
): TaskColumn[] {
  return definitions
    .filter(
      (definition) =>
        !ROW_DRAWN_PROPERTY_IDS.has(definition.id) &&
        isPickableProperty(definition, { forEntityType: 'TASK' })
    )
    .map(
      (definition): TaskColumn => ({
        kind: 'property',
        id: taskPropertyColumnId(definition.id),
        label: definition.displayName,
        defaultWidth: PROPERTY_COLUMN_DEFAULT_WIDTH,
        minWidth: PROPERTY_COLUMN_MIN_WIDTH,
        definition,
      })
    )
    .sort(
      (left, right) =>
        left.label.localeCompare(right.label) || left.id.localeCompare(right.id)
    );
}
