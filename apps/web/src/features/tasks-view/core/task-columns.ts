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
import { match } from 'ts-pattern';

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

/**
 * What a column shows, which sets how narrow and how wide it can be.
 * Built-in columns name theirs; a custom property's comes from its type
 * (`taskPropertyColumnKind`).
 */
export type TaskColumnKind =
  | 'date'
  | 'dateRange'
  | 'timestamp'
  | 'number'
  | 'boolean'
  | 'select'
  | 'multiSelect'
  | 'person'
  | 'creator'
  | 'project'
  | 'entity'
  | 'link'
  | 'tags'
  | 'parent'
  | 'text';

/**
 * Widths by what a column shows, in CSS pixels: the least that still reads,
 * the most that is still useful, and the width a new column starts at.
 * Dates and numbers are short; options and people medium; text and links
 * wide.
 */
export const TASK_COLUMN_WIDTHS: Record<
  TaskColumnKind,
  { min: number; max: number; default: number }
> = {
  // "Dec 19, 2026" and its icon and caret.
  date: { min: 112, max: 180, default: 144 },
  // A due date that can hold a start date: "Dec 9 – Dec 19, 2026".
  dateRange: { min: 128, max: 240, default: 144 },
  // "Dec 10", "2h", "Yesterday", and room before the resize line or the
  // list's end.
  timestamp: { min: 64, max: 144, default: 96 },
  number: { min: 64, max: 160, default: 96 },
  boolean: { min: 56, max: 120, default: 80 },
  select: { min: 96, max: 240, default: 144 },
  multiSelect: { min: 96, max: 360, default: 160 },
  // Assignees: stacked avatars, then "2 people" or a name.
  person: { min: 64, max: 280, default: 152 },
  // Created by: one avatar, then a name.
  creator: { min: 32, max: 220, default: 136 },
  // A pill: the project's icon, about ten letters of its name, the padding.
  project: { min: 120, max: 280, default: 136 },
  entity: { min: 96, max: 360, default: 160 },
  link: { min: 96, max: 360, default: 176 },
  // Tag chips, then "+N" for the rest.
  tags: { min: 112, max: 400, default: 176 },
  // A task pill: its status icon, a few words of its name.
  parent: { min: 120, max: 260, default: 160 },
  text: { min: 96, max: 480, default: 176 },
};

/** The width limits and starting width of a column of `kind`. */
function columnWidths(kind: TaskColumnKind) {
  const widths = TASK_COLUMN_WIDTHS[kind];
  return {
    defaultWidth: widths.default,
    minWidth: widths.min,
    maxWidth: widths.max,
  };
}

/** What a custom property's column shows, by the property's type. */
export function taskPropertyColumnKind(
  definition: Pick<
    PropertyDefinitionDomain,
    'valueType' | 'isMultiSelect' | 'specificEntityType'
  >
): TaskColumnKind {
  return (
    match(definition.valueType)
      .returnType<TaskColumnKind>()
      .with('DATE', () => 'date')
      .with('DATE_RANGE', () => 'dateRange')
      .with('NUMBER', () => 'number')
      .with('BOOLEAN', () => 'boolean')
      .with('SELECT_STRING', 'SELECT_NUMBER', () =>
        definition.isMultiSelect ? 'multiSelect' : 'select'
      )
      .with('TAG', () => 'multiSelect')
      .with('ENTITY', () =>
        definition.specificEntityType === 'USER' ? 'person' : 'entity'
      )
      .with('LINK', () => 'link')
      .with('STRING', () => 'text')
      // A type this build doesn't know yet reads as text.
      .exhaustive(() => 'text')
  );
}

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
    ...columnWidths('dateRange'),
    defaultShown: true,
  },
  {
    id: 'initiative',
    get label() {
      return t('viewMenus.project');
    },
    ...columnWidths('project'),
    defaultShown: true,
    hiddenBy: 'hideTaskProject',
  },
  {
    id: 'assignees',
    get label() {
      return t('tasksView.assignees');
    },
    ...columnWidths('person'),
    defaultShown: true,
    hiddenBy: 'hideTaskAssignees',
    people: { nameMinWidth: ASSIGNEES_NAME_MIN_WIDTH, unmodified: 'name' },
  },
  {
    id: 'tags',
    get label() {
      return t('viewMenus.tags');
    },
    ...columnWidths('tags'),
    // Tags drew at the end of the title before this column: it takes them
    // over while it shows (`TaskGridLayout`).
    defaultShown: true,
  },
  {
    id: 'parentTask',
    get label() {
      return t('viewMenus.parentTask');
    },
    ...columnWidths('parent'),
    // Off until chosen: a subtask's row already nests under its parent in the
    // tree layout. No sort: tasks have no parent sort.
    defaultShown: false,
  },
  {
    id: 'timestamp',
    get label() {
      return t('viewMenus.updated');
    },
    ...columnWidths('timestamp'),
    defaultShown: true,
  },
  {
    id: 'createdBy',
    get label() {
      return t('viewMenus.createdBy');
    },
    // Its least is as wide as an unmodified list draws it, so its first
    // resize leaves it be.
    ...columnWidths('creator'),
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

const SYSTEM_PROPERTY_ID_SET: ReadonlySet<string> = new Set(
  Object.values(SYSTEM_PROPERTY_IDS)
);

/**
 * Whether a property definition is one the product ships (Blocked by, Start
 * date, Effort...) and not one a person made. The definition's own `isSystem`
 * decides; the system property ids are the fallback.
 */
export function isBuiltInPropertyDefinition(
  definition: Pick<PropertyDefinitionDomain, 'id' | 'isSystem'>
): boolean {
  return definition.isSystem || SYSTEM_PROPERTY_ID_SET.has(definition.id);
}

/**
 * Whether a column is a custom property: a `property:` column of a definition
 * a person made. Built-in columns and system property columns are not.
 */
export function isCustomTaskColumn(
  column:
    | { kind: 'builtin' }
    | {
        kind: 'property';
        definition: Pick<PropertyDefinitionDomain, 'id' | 'isSystem'>;
      }
): boolean {
  return (
    column.kind === 'property' &&
    !isBuiltInPropertyDefinition(column.definition)
  );
}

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
      maxWidth: column.maxWidth,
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
        ...columnWidths(taskPropertyColumnKind(definition)),
        definition,
      })
    )
    .sort(
      (left, right) =>
        left.label.localeCompare(right.label) || left.id.localeCompare(right.id)
    );
}
