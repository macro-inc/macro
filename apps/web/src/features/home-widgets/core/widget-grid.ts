/**
 * Desktop Home's widget grid: four columns of rows a fixed height apart. A
 * widget the person resized spans whole cells; one they haven't spans half
 * the grid, two to a row, at its content's height. The grid's rows are a fine unit so a fitted
 * widget takes only the height it needs, and a sized one a whole number of
 * rows. Dragging a widget lands it before or after the one under the
 * pointer, in the grid's left-to-right, top-to-bottom order.
 */

import type { InsertionEdge } from '@app/components/drag-drop/horizontal-insertion';

/** Columns across the grid; the server holds a size to the same bounds. */
export const GRID_COLUMNS = 4;
/** The columns a widget the person never resized spans: half the grid. */
export const DEFAULT_WIDGET_COLUMNS = 2;
/** The fewest and most rows a sized widget spans. */
export const MIN_WIDGET_ROWS = 2;
export const MAX_WIDGET_ROWS = 12;

/** The space between widgets, across and down, in pixels. */
export const GRID_GAP_PX = 16;
/** One row of the grid, the space below it included, in pixels. */
export const GRID_ROW_PX = 56;
/** The grid's fine row unit, which divides a row evenly. */
export const GRID_UNIT_PX = 8;

/** The cells a widget spans. */
export type WidgetSize = { columns: number; rows: number };

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

/** How tall a widget of `rows` rows is, without the gap below it. */
export function sizedHeight(rows: number): number {
  return rows * GRID_ROW_PX - GRID_GAP_PX;
}

/**
 * The fine units a widget's slot spans: a sized one its rows, a fitted one
 * enough for `contentHeight` and the gap below it.
 */
export function slotUnits(
  size: WidgetSize | undefined,
  contentHeight: number
): number {
  const height = size ? sizedHeight(size.rows) : contentHeight;
  return Math.max(1, Math.ceil((height + GRID_GAP_PX) / GRID_UNIT_PX));
}

/** A grid cell's width at a grid width, in pixels. */
export function columnWidth(gridWidth: number): number {
  return (gridWidth - GRID_GAP_PX * (GRID_COLUMNS - 1)) / GRID_COLUMNS;
}

/** The columns a widget spans: its own, or half the grid. */
export function widgetColumns(size: WidgetSize | undefined): number {
  return size?.columns ?? DEFAULT_WIDGET_COLUMNS;
}

/** The widest the grid gets: wider than Home's composer column. */
export const MAX_GRID_WIDTH_PX = 1200;

/**
 * How the grid breaks out of a narrower column centred in a pane: its width
 * (the pane's room, up to `MAX_GRID_WIDTH_PX`, never narrower than the
 * column) and the left offset that keeps it centred on the column.
 */
export function gridBreakout(
  columnWidth: number,
  paneWidth: number
): { width: number; offset: number } {
  const width = Math.max(columnWidth, Math.min(MAX_GRID_WIDTH_PX, paneWidth));
  return { width, offset: (columnWidth - width) / 2 };
}

/** How many rows of cells to draw behind the grid: its rows and one more. */
export function backdropRows(gridHeight: number): number {
  return Math.max(MIN_WIDGET_ROWS, Math.ceil(gridHeight / GRID_ROW_PX) + 1);
}

/** The size a widget starts a resize at: its own, or what it shows now. */
export function startingSize(
  size: WidgetSize | undefined,
  height: number
): WidgetSize {
  if (size) return size;
  return {
    columns: DEFAULT_WIDGET_COLUMNS,
    rows: clamp(
      Math.round((height + GRID_GAP_PX) / GRID_ROW_PX),
      MIN_WIDGET_ROWS,
      MAX_WIDGET_ROWS
    ),
  };
}

/**
 * The size a widget whose slot started at `origin` takes with its corner at
 * `pointer`, in whole cells. It never grows past the grid's right edge from
 * the column it starts in, so it doesn't jump to the next row as it widens.
 */
export function resizeTo(input: {
  pointer: { x: number; y: number };
  origin: { left: number; top: number };
  gridLeft: number;
  gridWidth: number;
}): WidgetSize {
  const column = columnWidth(input.gridWidth);
  const pitch = column + GRID_GAP_PX;
  const startColumn = clamp(
    Math.round((input.origin.left - input.gridLeft) / pitch),
    0,
    GRID_COLUMNS - 1
  );
  return {
    columns: clamp(
      Math.round((input.pointer.x - input.origin.left + GRID_GAP_PX) / pitch),
      1,
      GRID_COLUMNS - startColumn
    ),
    rows: clamp(
      Math.round(
        (input.pointer.y - input.origin.top + GRID_GAP_PX) / GRID_ROW_PX
      ),
      MIN_WIDGET_ROWS,
      MAX_WIDGET_ROWS
    ),
  };
}

/** The size a key changes it to, or `undefined` for any other key. */
export function resizeByKey(
  size: WidgetSize,
  key: string
): WidgetSize | undefined {
  const step = (columns: number, rows: number) => ({
    columns: clamp(size.columns + columns, 1, GRID_COLUMNS),
    rows: clamp(size.rows + rows, MIN_WIDGET_ROWS, MAX_WIDGET_ROWS),
  });
  switch (key) {
    case 'ArrowLeft':
      return step(-1, 0);
    case 'ArrowRight':
      return step(1, 0);
    case 'ArrowUp':
      return step(0, -1);
    case 'ArrowDown':
      return step(0, 1);
    default:
      return undefined;
  }
}

type Rect = { left: number; right: number; top: number; bottom: number };

/** Where a dragged widget lands. */
export type GridLanding = {
  targetId: string;
  edge: InsertionEdge;
  /** The indicator's line, in viewport pixels. */
  line: { x: number; top: number; bottom: number };
};

/**
 * Where a dragged widget lands: beside the widget under the pointer (or the
 * nearest one), on the side of its nearer half. Nothing when the drop would
 * leave the order unchanged.
 */
export function gridLanding(input: {
  pointer: { x: number; y: number };
  /** In order. */
  items: readonly { id: string; rect: Rect }[];
  draggedId: string;
}): GridLanding | undefined {
  const { pointer, items } = input;
  const distance = ({ rect }: { rect: Rect }) => {
    const dx = Math.max(rect.left - pointer.x, 0, pointer.x - rect.right);
    const dy = Math.max(rect.top - pointer.y, 0, pointer.y - rect.bottom);
    return dx * dx + dy * dy;
  };
  let target: (typeof items)[number] | undefined;
  for (const item of items) {
    if (!target || distance(item) < distance(target)) target = item;
  }
  if (!target) return undefined;

  const { rect } = target;
  const edge: InsertionEdge =
    pointer.x < (rect.left + rect.right) / 2 ? 'before' : 'after';
  const from = items.findIndex((item) => item.id === input.draggedId);
  const insertion = items.indexOf(target) + Number(edge === 'after');
  if (from < 0 || insertion === from || insertion === from + 1)
    return undefined;

  const half = GRID_GAP_PX / 2;
  return {
    targetId: target.id,
    edge,
    line: {
      x: edge === 'before' ? rect.left - half : rect.right + half,
      top: rect.top,
      bottom: rect.bottom,
    },
  };
}

/** The order with `id` moved to `edge` of `targetId`. */
export function placeWidget(
  order: readonly string[],
  id: string,
  targetId: string,
  edge: InsertionEdge
): string[] {
  const next = order.filter((item) => item !== id);
  const target = next.indexOf(targetId);
  if (target < 0 || !order.includes(id)) return [...order];
  next.splice(target + Number(edge === 'after'), 0, id);
  return next;
}
