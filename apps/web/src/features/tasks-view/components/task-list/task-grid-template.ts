import type {
  ColumnWidths,
  ResolvedColumn,
} from '@app/components/list/columns/column-layout';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { DataType } from '@service-storage/generated/schemas/dataType';
import { EntityType } from '@service-storage/generated/schemas/entityType';
import {
  TASK_TITLE_COLUMN,
  type TaskColumn,
  type TaskListColumn,
} from '../../core/task-columns';

export type TaskGridColumnId =
  | 'indicator'
  | 'content'
  | 'status'
  | 'priority'
  | 'initiative'
  | 'assignees'
  | 'tags'
  | 'parentTask'
  | 'dueDate'
  | 'createdBy'
  | 'timestamp';

const COLUMN_WIDTHS: Record<TaskGridColumnId, string> = {
  indicator: '1rem',
  content: 'minmax(0, 100%)',
  status: 'var(--task-col-status, 7rem)',
  priority: 'var(--task-col-priority, 7rem)',
  initiative: 'var(--task-col-initiative, 8rem)',
  assignees: 'var(--task-col-assignees, 7rem)',
  tags: 'var(--task-col-tags, 11rem)',
  parentTask: 'var(--task-col-parent-task, 10rem)',
  dueDate: 'var(--task-col-due-date, 8.5rem)',
  createdBy: 'var(--task-col-created-by, 7rem)',
  timestamp: 'var(--task-col-timestamp, 5rem)',
};

export const TASK_DUE_DATE_COLUMN = {
  id: 'dueDate',
  label: 'Due date',
  defId: SYSTEM_PROPERTY_IDS.DUE_DATE,
  dataType: DataType.DATE,
  isMultiSelect: false,
  specificEntityType: null,
  width: COLUMN_WIDTHS.dueDate,
} as const;
export const TASK_ASSIGNEES_COLUMN = {
  id: 'assignees',
  label: 'Assignees',
  defId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  dataType: DataType.ENTITY,
  isMultiSelect: true,
  specificEntityType: EntityType.USER,
  width: COLUMN_WIDTHS.assignees,
} as const;
export const TASK_GRID_COLUMNS = [
  {
    id: 'status',
    label: 'Status',
    defId: SYSTEM_PROPERTY_IDS.STATUS,
    dataType: DataType.SELECT_STRING,
    isMultiSelect: false,
    specificEntityType: null,
    sortKey: 'status',
    width: COLUMN_WIDTHS.status,
  },
  {
    id: 'priority',
    label: 'Priority',
    defId: SYSTEM_PROPERTY_IDS.PRIORITY,
    dataType: DataType.SELECT_STRING,
    isMultiSelect: false,
    specificEntityType: null,
    sortKey: 'priority',
    width: COLUMN_WIDTHS.priority,
  },
  TASK_DUE_DATE_COLUMN,
  TASK_ASSIGNEES_COLUMN,
] as const;

/** The task's project, shown only while Projects is enabled. */
export const TASK_PROJECT_COLUMN = {
  id: 'initiative',
  label: 'Project',
  defId: SYSTEM_PROPERTY_IDS.PROJECT,
  dataType: DataType.ENTITY,
  isMultiSelect: false,
  specificEntityType: EntityType.INITIATIVE,
  width: COLUMN_WIDTHS.initiative,
} as const;

export type TaskGridColumn =
  | (typeof TASK_GRID_COLUMNS)[number]
  | typeof TASK_PROJECT_COLUMN;

/** Default grid order places Due date, Project, then Assignees. */
export const DEFAULT_TASK_GRID_COLUMNS = [
  'indicator',
  'content',
  'status',
  'priority',
  'dueDate',
  'initiative',
  'assignees',
  'tags',
  'createdBy',
  'timestamp',
] as const satisfies readonly TaskGridColumnId[];

export function taskGridTemplate(
  columns: readonly TaskGridColumnId[] = DEFAULT_TASK_GRID_COLUMNS
) {
  return {
    'grid-template-columns': columns.map((id) => COLUMN_WIDTHS[id]).join(' '),
    'grid-template-areas': `"${columns.join(' ')}"`,
  };
}

/** A column id as a CSS name: a custom column's id has a colon. */
export function taskColumnCssName(id: string) {
  return id.replace(/[^\w-]/g, '-');
}

const columnWidthVariable = (id: string) =>
  `--task-column-${taskColumnCssName(id)}`;

const TABLE_TITLE_MIN_WIDTH = '16rem';
const ELASTIC_TITLE_TRACK = `minmax(${TABLE_TITLE_MIN_WIDTH}, 1fr)`;
// The last column's room before the row's end, at least, after a title
// with a width. An elastic title's list has none: its end track has no least
// width, so the room would go to the title, and the title would give it back
// (moving the columns before a resized one) once that track opens.
const END_ROOM = '0.5rem';
// The room narrower columns leave, as far as the list has it: the grid
// grows this track before the title's. It has no least width: an unmodified
// list has no such track, so the first resize must not take room from the title.
const ELASTIC_END_TRACK = 'minmax(0px, var(--task-table-filler))';
// After a title with a width, the rest of the list.
const SIZED_END_TRACK = `minmax(${END_ROOM}, 1fr)`;

/**
 * How wide a column is on an unmodified wide list: a built-in column's width
 * comes from CSS there, and a custom column has its default width.
 */
function referenceWidth(column: TaskColumn) {
  return column.kind === 'builtin' && column.id in COLUMN_WIDTHS
    ? COLUMN_WIDTHS[column.id as TaskGridColumnId]
    : `${column.defaultWidth}px`;
}

/** The sum of CSS lengths. */
const sum = (lengths: readonly string[]) =>
  `(${['0px', ...lengths].join(' + ')})`;

/**
 * The list root's CSS variables in table mode. Rows and the header read
 * them, so a new width restyles the root only.
 *
 * A title a person sized (`titleWidth`) has that width, and the room after
 * the last column goes to a last track, at least 0.5rem wide. The rest of
 * this applies while the title has no width.
 *
 * Each column is as wide as its layout says: its stored width, or its
 * default width, which the title makes room for. The title is otherwise as
 * wide as on an unmodified list, where CSS sizes the columns (their
 * reference widths), and at least 16rem. It never takes or gives room when a
 * person resizes a column: a resized column wider than its reference width
 * pushes the columns after it right and widens the row past the list
 * (`--task-table-overflow`), and a narrower one leaves room after the last
 * column (`--task-table-filler`) while the list has it. A list narrower than
 * the columns and a 16rem title (`--task-table-tracks-width`) scrolls
 * sideways.
 */
export function taskColumnWidthVariables(
  columns: readonly ResolvedColumn<TaskColumn>[],
  titleWidth?: number
): Record<string, string> {
  const widths = columns.map((column) => `${column.width}px`);
  const columnVariables = Object.fromEntries(
    columns.map((column, index) => [
      columnWidthVariable(column.spec.id),
      widths[index],
    ])
  );
  if (titleWidth !== undefined) {
    const title = `${titleWidth}px`;
    return {
      ...columnVariables,
      '--task-table-title': title,
      '--task-table-end': SIZED_END_TRACK,
      '--task-table-filler': '0px',
      '--task-table-overflow': '0px',
      '--task-table-tracks-width': `calc(${COLUMN_WIDTHS.indicator} + ${title} + ${sum(widths)} + ${END_ROOM})`,
    };
  }

  const sized = columns.filter((column) => column.sized);
  const sizedWidth = `${sized.reduce((total, column) => total + column.width, 0)}px`;
  const sizedReference = sum(
    sized.map((column) => referenceWidth(column.spec))
  );
  return {
    ...columnVariables,
    '--task-table-title': ELASTIC_TITLE_TRACK,
    '--task-table-end': ELASTIC_END_TRACK,
    '--task-table-filler': `max(0px, ${sizedReference} - ${sizedWidth})`,
    '--task-table-overflow': `max(0px, ${sizedWidth} - ${sizedReference})`,
    '--task-table-tracks-width': `calc(${COLUMN_WIDTHS.indicator} + ${TABLE_TITLE_MIN_WIDTH} + ${sum(widths)})`,
  };
}

/**
 * A task list's grid: the checkbox unless the row hides it, the title, then
 * the list's columns. Status and Priority are edited beside the title.
 *
 * In table mode a person chose the columns: the title, each column and a
 * last track take the widths the list root sets (`taskColumnWidthVariables`). A custom column has no
 * other width, so it reads the root's in either mode.
 */
export function taskListGridTemplate(
  columns: readonly TaskListColumn[],
  options: { checkbox?: boolean; table?: boolean } = {}
) {
  const checkbox = options.checkbox !== false;
  const title = options.table
    ? 'var(--task-table-title)'
    : COLUMN_WIDTHS.content;
  const tracks = columns.map((column) =>
    options.table || column.kind === 'property'
      ? `var(${columnWidthVariable(column.id)})`
      : COLUMN_WIDTHS[column.id]
  );
  const areas = columns.map((column) =>
    column.kind === 'property' ? taskColumnCssName(column.id) : column.id
  );

  return {
    'grid-template-columns': [
      ...(checkbox ? [COLUMN_WIDTHS.indicator] : []),
      title,
      ...tracks,
      ...(options.table ? ['var(--task-table-end)'] : []),
    ].join(' '),
    'grid-template-areas': `"${[
      ...(checkbox ? ['indicator'] : []),
      'content',
      ...areas,
      ...(options.table ? ['.'] : []),
    ].join(' ')}"`,
  };
}

/**
 * The FLIP key (`createFlip`) of a task row's content, which shifts sideways
 * with the row's indent in the tree layout. `rowKey` is the row's own key.
 */
export const taskContentFlipKey = (rowKey: string) => `${rowKey}:content`;

/** The FLIP key of the part of a drop line that a task row draws. */
export const taskDropLineFlipKey = (rowKey: string) => `${rowKey}:line`;

/**
 * The FLIP key of a column's cell in one task's row, or in the header when
 * `taskId` is `undefined`: a reorder of the columns glides them.
 */
export const taskColumnFlipKey = (
  taskId: string | undefined,
  columnId: string
) => `column:${taskId ?? 'header'}:${columnId}`;

// A task list header's grid starts with the checkbox and the title.
const LEADING_TRACKS = 2;

/**
 * Each column's width on screen in CSS pixels, read from a task list header
 * row's grid tracks, and the title's under `TASK_TITLE_COLUMN`'s id. Empty
 * while the row is not laid out.
 *
 * It tells an unmodified list, which sizes its columns in CSS, how wide each
 * one is drawn, and a title that fills the room how wide it is.
 */
export function taskColumnTrackWidths(
  headerRow: HTMLElement,
  columns: readonly TaskListColumn[]
): ColumnWidths {
  // A laid-out grid reports each track as a pixel length. Table mode adds a
  // last track after the columns.
  const tracks = getComputedStyle(headerRow).gridTemplateColumns.split(' ');
  const laidOut =
    tracks.length >= LEADING_TRACKS + columns.length &&
    tracks.every((track) => /^[\d.]+px$/.test(track));
  if (!laidOut) return {};

  return Object.fromEntries([
    [TASK_TITLE_COLUMN.id, Number.parseFloat(tracks[LEADING_TRACKS - 1])],
    ...columns.map((column, index) => [
      column.id,
      Number.parseFloat(tracks[LEADING_TRACKS + index]),
    ]),
  ]);
}
