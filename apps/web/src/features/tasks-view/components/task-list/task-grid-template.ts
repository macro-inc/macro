import type {
  ColumnWidths,
  ResolvedColumn,
} from '@app/components/list/columns/column-layout';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { DataType } from '@service-storage/generated/schemas/dataType';
import { EntityType } from '@service-storage/generated/schemas/entityType';
import type { TaskListColumn } from '../../core/task-columns';

export type TaskGridColumnId =
  | 'indicator'
  | 'content'
  | 'status'
  | 'priority'
  | 'initiative'
  | 'assignees'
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

const TABLE_TITLE_MIN_REM = 16;
const TABLE_TITLE_MIN_WIDTH = `${TABLE_TITLE_MIN_REM}rem`;
const TABLE_TITLE_TRACK = `minmax(${TABLE_TITLE_MIN_WIDTH}, 1fr)`;

/**
 * The list root's CSS variables in table mode: each shown column's width, and
 * the narrowest the tracks of a row can be. Rows and the header read the
 * widths, so a new width restyles the root only. A list narrower than the
 * tracks scrolls sideways.
 */
export function taskColumnWidthVariables(
  columns: readonly ResolvedColumn[]
): Record<string, string> {
  const columnsWidth = columns.reduce((sum, column) => sum + column.width, 0);
  return {
    ...Object.fromEntries(
      columns.map((column) => [
        columnWidthVariable(column.spec.id),
        `${column.width}px`,
      ])
    ),
    '--task-table-tracks-width': `calc(${COLUMN_WIDTHS.indicator} + ${TABLE_TITLE_MIN_WIDTH} + ${columnsWidth}px)`,
  };
}

/**
 * A task list's grid: the checkbox unless the row hides it, the title, then
 * the list's columns. Status and Priority are edited beside the title.
 *
 * In table mode a person chose the columns: each track is the width the list
 * root sets, and the title keeps at least 16rem. A custom column has no other
 * width, so it reads the root's in either mode.
 */
export function taskListGridTemplate(
  columns: readonly TaskListColumn[],
  options: { checkbox?: boolean; table?: boolean } = {}
) {
  const checkbox = options.checkbox !== false;
  const title = options.table ? TABLE_TITLE_TRACK : COLUMN_WIDTHS.content;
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
    ].join(' '),
    'grid-template-areas': `"${[
      ...(checkbox ? ['indicator'] : []),
      'content',
      ...areas,
    ].join(' ')}"`,
  };
}

/**
 * The FLIP key (`createFlip`) of a task row's content, which shifts sideways
 * with the row's depth in the tree layout. `rowKey` is the row's own key.
 */
export const taskContentFlipKey = (rowKey: string) => `${rowKey}:content`;

/** The FLIP key of the part of a drop line that a task row draws. */
export const taskDropLineFlipKey = (rowKey: string) => `${rowKey}:line`;

// A task list header's grid starts with the checkbox and the title.
const LEADING_TRACKS = 2;
const TITLE_TRACK = 1;

/**
 * The width of each grid track of a task list header row, in CSS pixels.
 * `undefined` while the row is not laid out.
 */
function headerTrackWidths(
  headerRow: HTMLElement,
  columnCount: number
): number[] | undefined {
  // A laid-out grid reports each track as a pixel length.
  const tracks = getComputedStyle(headerRow).gridTemplateColumns.split(' ');
  const laidOut =
    tracks.length === LEADING_TRACKS + columnCount &&
    tracks.every((track) => /^[\d.]+px$/.test(track));
  return laidOut ? tracks.map(Number.parseFloat) : undefined;
}

/**
 * Each column's width on screen in CSS pixels, read from a task list header
 * row's grid tracks. Empty while the row is not laid out.
 *
 * It tells an unmodified list, which sizes its columns in CSS, how wide each
 * one is drawn.
 */
export function taskColumnTrackWidths(
  headerRow: HTMLElement,
  columns: readonly TaskListColumn[]
): ColumnWidths {
  const tracks = headerTrackWidths(headerRow, columns.length);
  if (!tracks) return {};

  return Object.fromEntries(
    columns.map((column, index) => [column.id, tracks[LEADING_TRACKS + index]])
  );
}

/**
 * How many whole CSS pixels wider than table mode's minimum the title is,
 * read from a task list header row's grid tracks: the room a column can take
 * from the title. `undefined` while the row is not laid out.
 */
export function taskTitleSlack(
  headerRow: HTMLElement,
  columns: readonly TaskListColumn[]
): number | undefined {
  const title = headerTrackWidths(headerRow, columns.length)?.[TITLE_TRACK];
  if (title === undefined) return undefined;

  const rem = Number.parseFloat(
    getComputedStyle(document.documentElement).fontSize
  );
  return Math.max(0, Math.floor(title - TABLE_TITLE_MIN_REM * rem));
}

/**
 * Which side of a column moves when its width changes, read from a task list
 * header row's grid tracks.
 *
 * The title takes the room the columns leave, and they end at the list's
 * right edge. So a wider column moves its left side, and the title gives up
 * the room. Once the title is at table mode's minimum the list grows past
 * its right edge instead, and the column's right side moves.
 */
export function taskColumnMovingSide(
  headerRow: HTMLElement,
  columns: readonly TaskListColumn[]
): 'left' | 'right' {
  const slack = taskTitleSlack(headerRow, columns);
  if (slack === undefined) return 'left';

  // Less than a pixel of room is none: a width is a whole number of pixels.
  return slack >= 1 ? 'left' : 'right';
}
