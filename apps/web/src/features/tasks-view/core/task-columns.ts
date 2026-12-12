import {
  type ColumnLayout,
  type ColumnSpec,
  columnWidthLimits,
} from '@app/components/list/columns/column-layout';
import { t } from '@app/lib/i18n';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyDefinitionDomain } from '@property/types';
import { isPickableProperty } from '@property/utils/pickable-property';
import { propertyDisplayName } from '@property/utils/system-labels';

/** The host props that remove a built-in column from a task list. */
export type TaskColumnHostHides = {
  hideTaskProject?: boolean;
  hideTaskAssignees?: boolean;
};

/**
 * How a column of people draws them: their avatars alone, or the avatars and
 * a name or a count.
 */
export type PersonCellVariant = 'avatar' | 'name';

/** How a column of people chooses its variant. */
export type PersonColumnRule = {
  /** The narrowest the column shows names at, in CSS pixels. */
  nameMinWidth: number;
  /** The variant of an unmodified list, which sizes its columns in CSS. */
  unmodified: PersonCellVariant;
};

/** One built-in column a person can show or hide. `hiddenBy` names the host prop that removes it. */
export type TaskBuiltinColumn = ColumnSpec & {
  defaultShown: boolean;
  hiddenBy?: keyof TaskColumnHostHides;
  /** Set for a column of people. */
  people?: PersonColumnRule;
};

// The narrowest widths that show names, measured on a list row. Created by
// fits its avatar and about six letters; Assignees fits a pill's padding, two
// stacked avatars, "2 people" and the caret. Narrower, avatars alone.
const CREATED_BY_NAME_MIN_WIDTH = 72;
const ASSIGNEES_NAME_MIN_WIDTH = 120;

/**
 * Every built-in column, in the default order. A new column is one entry here
 * and one cell renderer. The row's indicator and title are fixed and never
 * listed.
 */
export const TASK_BUILTIN_COLUMNS = [
  {
    id: 'dueDate',
    get label() {
      return t('viewMenus.dueDate');
    },
    defaultWidth: 144,
    minWidth: 64,
    defaultShown: true,
  },
  {
    id: 'initiative',
    get label() {
      return t('viewMenus.project');
    },
    defaultWidth: 136,
    minWidth: 64,
    defaultShown: true,
    hiddenBy: 'hideTaskProject',
  },
  {
    id: 'assignees',
    get label() {
      return t('tasksView.assignees');
    },
    defaultWidth: 152,
    minWidth: 64,
    defaultShown: true,
    hiddenBy: 'hideTaskAssignees',
    people: { nameMinWidth: ASSIGNEES_NAME_MIN_WIDTH, unmodified: 'name' },
  },
  {
    id: 'timestamp',
    get label() {
      return t('viewMenus.updated');
    },
    defaultWidth: 80,
    minWidth: 56,
    defaultShown: true,
  },
  {
    id: 'createdBy',
    get label() {
      return t('viewMenus.createdBy');
    },
    defaultWidth: 136,
    // As wide as an unmodified list draws it, so its first resize leaves it be.
    minWidth: 32,
    defaultShown: true,
    // An unmodified list has room for the avatar only, at the row's end.
    people: { nameMinWidth: CREATED_BY_NAME_MIN_WIDTH, unmodified: 'avatar' },
  },
] as const satisfies readonly TaskBuiltinColumn[];

export type TaskBuiltinColumnId = (typeof TASK_BUILTIN_COLUMNS)[number]['id'];

/**
 * The title, which a person can resize but not move or hide. A layout names
 * it only while it has a width; without one it fills the room the columns
 * leave. No host offers it as a column, so a client that does not know it
 * skips its entry.
 */
export const TASK_TITLE_COLUMN = {
  id: 'content',
  get label() {
    return t('viewMenus.task');
  },
  // Without a width the title has at least 16rem, the elastic title's least.
  defaultWidth: 256,
  // The status and priority icons, and a few words of the title.
  minWidth: 192,
} as const satisfies ColumnSpec;

/** The title's width in `layout`, or `undefined` while it fills the room. */
export function taskTitleWidth(
  layout: ColumnLayout | undefined
): number | undefined {
  return layout?.find((entry) => entry.id === TASK_TITLE_COLUMN.id)?.width;
}

/**
 * The layout with the title at `width`, clamped to its limits, or filling
 * the room when `width` is `undefined`. The title's entry comes first.
 */
export function withTaskTitleWidth(
  layout: ColumnLayout,
  width: number | undefined
): ColumnLayout {
  const columns = layout.filter((entry) => entry.id !== TASK_TITLE_COLUMN.id);
  if (width === undefined) return columns;

  const { minWidth, maxWidth } = columnWidthLimits(TASK_TITLE_COLUMN);
  const clamped = Math.min(Math.max(Math.round(width), minWidth), maxWidth);
  return [{ id: TASK_TITLE_COLUMN.id, width: clamped }, ...columns];
}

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

/**
 * How a column of people draws them at `width`, its width in a list with a
 * column layout. `undefined` is an unmodified list.
 */
export function personCellVariant(
  rule: PersonColumnRule,
  width: number | undefined
): PersonCellVariant {
  if (width === undefined) return rule.unmodified;
  return width >= rule.nameMinWidth ? 'name' : 'avatar';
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
        get label() {
          return propertyDisplayName(definition);
        },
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
