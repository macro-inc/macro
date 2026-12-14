/** A table's typed views as the grid, board and timeline draw them, and the layouts new views start with. */

import { moveBeside } from '@app/components/list/columns/move-beside';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import type { ViewColumn } from '@service-storage/generated/schemas/viewColumn';
import type { ViewLayout } from '@service-storage/generated/schemas/viewLayout';
import { err, ok, type Result } from 'neverthrow';
import { match } from 'ts-pattern';
import type {
  FilterNode,
  LaneKey,
} from '../../../lib/core/database-sql/generated/types';
import { type DatabaseViewColumn, isBoardGroupColumn } from './database-view';
import { titleColumn } from './table';
import type { DatabaseViewState } from './view-state';

/** A table layout's column, with its width and whether its text wraps. */
export type LayoutColumn = {
  column: DatabaseViewColumn;
  width: number | null;
  /** Unset, the column's text wraps. */
  wrap: boolean | null;
};

/** A text column, whose cells can wrap onto more lines. */
export function isWrappableColumn(
  column: Pick<DatabaseViewColumn, 'dataType' | 'relation'>
): boolean {
  return column.dataType === 'STRING' && !column.relation;
}

/** Whether a table shows the column's text on as many lines as it needs. */
export function wrapsText(
  column: Pick<DatabaseViewColumn, 'dataType' | 'relation'>,
  wrap: boolean | null
): boolean {
  return isWrappableColumn(column) && wrap !== false;
}

/**
 * Every column in display order: the layout's listed ones first, then the
 * rest in the table's order. A board or timeline lists none.
 */
export function layoutColumns(
  layout: ViewLayout,
  columns: readonly DatabaseViewColumn[]
): LayoutColumn[] {
  const listed = layout.kind === 'table' ? layout.columns : [];
  const byId = new Map(columns.map((column) => [column.id, column]));
  const shown = listed.flatMap((entry) => {
    const column = byId.get(entry.column);
    return column
      ? [{ column, width: entry.width ?? null, wrap: entry.wrap ?? null }]
      : [];
  });
  const named = new Set(shown.map((entry) => entry.column.id));
  return [
    ...shown,
    ...columns
      .filter((column) => !named.has(column.id))
      .map((column) => ({ column, width: null, wrap: null })),
  ];
}

function tableLayout(entries: readonly LayoutColumn[]): ViewLayout {
  return {
    kind: 'table',
    columns: entries.map(
      (entry): ViewColumn => ({
        column: entry.column.id,
        width: entry.width,
        // Left out while unset, as layouts saved before it say nothing.
        ...(entry.wrap === null ? {} : { wrap: entry.wrap }),
      })
    ),
  };
}

/** The table layout with one column's width or wrapping changed. */
export function withLayoutColumn(
  layout: ViewLayout,
  columns: readonly DatabaseViewColumn[],
  columnId: string,
  change: Partial<Pick<LayoutColumn, 'width' | 'wrap'>>
): ViewLayout {
  return tableLayout(
    layoutColumns(layout, columns).map((entry) =>
      entry.column.id === columnId ? { ...entry, ...change } : entry
    )
  );
}

/** The table layout with its columns in `order`; columns it leaves out keep their places after. */
export function withLayoutOrder(
  layout: ViewLayout,
  columns: readonly DatabaseViewColumn[],
  order: readonly string[]
): ViewLayout {
  const entries = layoutColumns(layout, columns);
  const byId = new Map(entries.map((entry) => [entry.column.id, entry]));
  const ordered = order.flatMap((id) => {
    const entry = byId.get(id);
    return entry ? [entry] : [];
  });
  const placed = new Set(ordered.map((entry) => entry.column.id));
  return tableLayout([
    ...ordered,
    ...entries.filter((entry) => !placed.has(entry.column.id)),
  ]);
}

/**
 * The view of every row in the table's order, which a table always has:
 * not stored, so changing it changes only what this viewer sees.
 */
export function allRecordsView(table: {
  id: string;
  database_id: string;
}): DatabaseView {
  const epoch = new Date(0).toISOString();
  return {
    id: table.id,
    databaseId: table.database_id,
    tableId: table.id,
    name: 'All records',
    // The first key of an empty list: the engine reads only minted keys.
    position: '80',
    query: { filter: null, sort: [] },
    layout: { kind: 'table', columns: [] },
    display: null,
    createdAt: epoch,
    updatedAt: epoch,
  };
}

/** The single selects and single-person columns a board can group by. */
export function boardGroupColumns(
  columns: readonly DatabaseViewColumn[]
): DatabaseViewColumn[] {
  return columns.filter(isBoardGroupColumn);
}

/**
 * A new board grouped by `groupBy`, its cards titled by the first column and
 * showing the first few other fields.
 */
export function boardLayout(
  groupBy: string,
  columns: readonly DatabaseViewColumn[]
): ViewLayout {
  // `groupBy` is one of the columns, so there is a first one.
  const title = titleColumn(columns)?.id ?? groupBy;
  return {
    kind: 'board',
    groupBy,
    title,
    lanes: [],
    cardFields: columns
      .filter((column) => column.id !== groupBy && column.id !== title)
      .slice(0, 3)
      .map((column) => column.id),
    hideEmptyLanes: false,
  };
}

/** The date-range columns a timeline can lay its bars along. */
export function timelineRangeColumns(
  columns: readonly DatabaseViewColumn[]
): DatabaseViewColumn[] {
  return columns.filter(
    (column) => column.dataType === 'DATE_RANGE' && !column.relation
  );
}

/** A new timeline along `range`, its bars labelled by the first column, ungrouped, uncolored and showing no other fields. */
export function timelineLayout(
  range: string,
  columns: readonly DatabaseViewColumn[]
): ViewLayout {
  return {
    kind: 'timeline',
    range,
    title: titleColumn(columns)?.id ?? range,
    groupBy: null,
    barFields: [],
    colorBy: null,
  };
}

/** A lane as one string: for keyed lists, drop targets and comparing lanes. */
export function laneId(lane: LaneKey): string {
  return match(lane)
    .with({ kind: 'option' }, ({ id }) => `option:${id}`)
    .with({ kind: 'user' }, ({ id }) => `user:${id}`)
    .with({ kind: 'none' }, () => 'no-option')
    .exhaustive();
}

/** Whether two lane keys name the same lane. */
export function sameLane(left: LaneKey, right: LaneKey): boolean {
  return laneId(left) === laneId(right);
}

/** A person's lane is named by their email, the part of their user id after `macro|`. */
function personLabel(userId: string): string {
  const separator = userId.indexOf('|');
  return separator < 0 ? userId : userId.slice(separator + 1);
}

/**
 * What a board lane is called: its option's label, its person, or
 * `No <column>` for cards with an empty cell.
 */
export function laneLabel(
  groupColumn: DatabaseViewColumn,
  lane: LaneKey
): string {
  const empty = `No ${groupColumn.name.toLocaleLowerCase()}`;
  return match(lane)
    .with(
      { kind: 'option' },
      ({ id }) =>
        groupColumn.options.find((entry) => entry.id === id)?.label ?? empty
    )
    .with({ kind: 'user' }, ({ id }) => personLabel(id))
    .with({ kind: 'none' }, () => empty)
    .exhaustive();
}

/** The grid value a card created in `lane` starts with in the grouping column. */
export function laneValue(
  groupColumn: DatabaseViewColumn,
  lane: LaneKey
): string | undefined {
  return match(lane)
    .with(
      { kind: 'option' },
      ({ id }) => groupColumn.options.find((option) => option.id === id)?.label
    )
    .with({ kind: 'user' }, ({ id }) => id)
    .with({ kind: 'none' }, () => undefined)
    .exhaustive();
}

type BoardLayout = Extract<ViewLayout, { kind: 'board' }>;

/** The column a board titles its cards, or a timeline labels its bars, by. */
export function cardTitleColumn(
  layout: { title: string },
  columns: readonly DatabaseViewColumn[]
): DatabaseViewColumn | undefined {
  return columns.find((column) => column.id === layout.title);
}

/** The board with its lanes in `order`, keeping each lane's hidden flag. */
export function withLaneOrder(
  layout: BoardLayout,
  order: readonly LaneKey[]
): BoardLayout {
  return {
    ...layout,
    lanes: order.map((key) => ({
      key,
      hidden: layout.lanes.some(
        (lane) => sameLane(lane.key, key) && !!lane.hidden
      ),
    })),
  };
}

/** The board with one lane hidden or shown; the lanes it lists keep their order. */
export function withLaneHidden(
  layout: BoardLayout,
  key: LaneKey,
  hidden: boolean
): BoardLayout {
  const listed = layout.lanes.some((lane) => sameLane(lane.key, key));
  return {
    ...layout,
    lanes: listed
      ? layout.lanes.map((lane) =>
          sameLane(lane.key, key) ? { ...lane, hidden } : lane
        )
      : [...layout.lanes, { key, hidden }],
  };
}

function withoutColumnNode(
  node: FilterNode,
  columnId: string
): FilterNode | undefined {
  if (node.kind === 'condition')
    return node.column === columnId ? undefined : node;
  const conditions = node.conditions.flatMap((child) => {
    const kept = withoutColumnNode(child, columnId);
    return kept ? [kept] : [];
  });
  return conditions.length ? { ...node, conditions } : undefined;
}

/** Why a column cannot be removed from a view, as the service refuses too. */
export type ColumnInUse =
  | { kind: 'board-groups-by-column' }
  | { kind: 'timeline-spans-column' };

/**
 * The view without a removed column: its conditions, sort key and layout
 * entry go, and a timeline grouped or colored by it no longer is. A board
 * grouped by it, or a timeline along it, has nothing else to lay out by, so
 * the column cannot be removed from it.
 */
export function withoutColumn<T extends DatabaseViewState>(
  view: T,
  columnId: string
): Result<T, ColumnInUse> {
  if (view.layout.kind === 'board' && view.layout.groupBy === columnId)
    return err({ kind: 'board-groups-by-column' });
  if (view.layout.kind === 'timeline' && view.layout.range === columnId)
    return err({ kind: 'timeline-spans-column' });
  const filter = view.query.filter;
  const kept = filter
    ? withoutColumnNode({ kind: 'group', ...filter }, columnId)
    : undefined;
  return ok({
    ...view,
    query: {
      filter:
        kept?.kind === 'group'
          ? { conjunction: kept.conjunction, conditions: kept.conditions }
          : null,
      sort: (view.query.sort ?? []).filter((key) => key.column !== columnId),
    },
    layout: match(view.layout)
      .returnType<ViewLayout>()
      .with({ kind: 'table' }, (layout) => ({
        ...layout,
        columns: layout.columns.filter((entry) => entry.column !== columnId),
      }))
      .with({ kind: 'board' }, (layout) => ({
        ...layout,
        cardFields: layout.cardFields.filter((id) => id !== columnId),
      }))
      .with({ kind: 'timeline' }, (layout) => ({
        ...layout,
        groupBy: layout.groupBy === columnId ? null : layout.groupBy,
        barFields: (layout.barFields ?? []).filter((id) => id !== columnId),
        colorBy: layout.colorBy === columnId ? null : layout.colorBy,
      }))
      .exhaustive(),
  });
}

/** The view order with `id` dropped onto `target`'s place; unchanged when either is unknown or they are the same. */
export function movedViewOrder(
  order: readonly string[],
  id: string,
  target: string
): string[] {
  const edge = order.indexOf(id) < order.indexOf(target) ? 'after' : 'before';
  return moveBeside(order, id, target, edge) ?? [...order];
}
