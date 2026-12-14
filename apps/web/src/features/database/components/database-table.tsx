import { debounce } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Key } from '@solid-primitives/keyed';
import { createElementSize } from '@solid-primitives/resize-observer';
import {
  createVirtualizer,
  defaultRangeExtractor,
  measureElement,
  type Range,
} from '@tanstack/solid-virtual';
import { DragDropProvider, DragOverlay } from '@thisbeyond/solid-dnd';
import { getHashedPaletteColor } from '@ui/utils/palette';
import {
  type Accessor,
  children,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
  untrack,
} from 'solid-js';
import { createHorizontalReorder } from '../../../components/drag-drop/create-horizontal-reorder';
import { createReorderItem } from '../../../components/drag-drop/create-reorder';
import { DragSessionSensors } from '../../../components/drag-drop/drag-session-sensors';
import { InsertionLine } from '../../../components/drag-drop/insertion-line';
import {
  ContextMenuContent,
  MenuItem,
  MenuSeparator,
} from '../../../lib/core/component/ContextMenu';
import {
  getDisplayNameParts,
  getInitials,
  macroIdToEmail,
  tryMacroId,
} from '../../../lib/core/user/index';
import type {
  DatabaseColumnCastsSource,
  DatabaseColumnConversion,
  DatabaseColumnTypeChange,
  DatabaseRelationTargets,
  DatabaseSchemaChange,
} from '../core/column-schema';
import type { DatabaseViewColumn } from '../core/database-view';
import type {
  GridCellControl,
  GridCellEditorOptions,
} from '../core/grid-cell-editor';
import {
  canEditCell,
  type DatabaseRow,
  TABLE_PREVIEW_ROW_HEIGHT,
} from '../core/table';
import {
  cellRangeBounds,
  createCellSelection,
} from '../primitives/cell-selection';
import type { DatabaseTableModel } from '../primitives/table-model';
import type { DatabaseColumnHeaderProps } from './database-column-header';
import { DatabaseColumnHeader } from './database-column-header';
import {
  DATABASE_ROW_HEIGHT,
  databaseTableTracks,
} from './database-table-layout';
import { DatabaseTableSummary } from './database-table-summary';

/** The cell this client has focused, as shared with the table's other viewers. */
export type DatabaseCellFocus = {
  rowId: string;
  columnId?: string;
  endRowId?: string;
  endColumnId?: string;
  editing: boolean;
};

/** Another viewer of the same table; no row or column means no cell. */
export type DatabaseCellPresence = {
  peerId?: string;
  userId: string;
  rowId?: string;
  columnId?: string;
  endRowId?: string;
  endColumnId?: string;
  editing: boolean;
  /** False for a viewer whose access is view-only; absent from older servers. */
  canEdit?: boolean;
};

/** Lets the host open a cell's editor or a header's rename; a target not yet mounted opens once it registers. */
export type DatabaseTableControls = {
  editCell: (rowId: string, columnId: string) => void;
  /**
   * Focuses a cell; without one, or when the table no longer shows it, the cell
   * that last had focus, the one now in its place, then the first in view.
   * Never one in `leaving`, a row about to go.
   */
  focusCell: (
    cell?: { rowId: string; columnId: string },
    leaving?: string
  ) => void;
  renameColumn: (columnId: string) => void;
};

/** Focus inside one of these means the cell's inline editor is open. */
const EDITOR_FIELDS =
  'input:not([type="checkbox"]), textarea, [contenteditable="true"]';
/** Portaled editors keep the cell current while they hold focus. */
const PORTALED_EDITORS = '[role="dialog"], [role="listbox"]';
// Half a 500-record page: the next page is requested well before the last row.
const PREFETCH_ROW_COUNT = 250;
/**
 * Rows mounted beyond the viewport in the scroll direction, and behind it.
 * Generous behind too: reversing a fast scroll must find rows already there.
 */
const ROWS_AHEAD = 60;
const ROWS_BEHIND = 40;
/** Row lines extend this far past the mounted rows, moving in steps this size. */
const ROW_LINES_STEP = 100;
/**
 * Main-thread time per frame spent turning row previews into live rows. Large
 * enough to finish the rows in view in a frame or two: each frame of upgrades
 * repaints the viewport and delays the tiles prepainted around it.
 */
const UPGRADE_BUDGET_MS = 50;
/** Rows turn live only once scrolling has paused this long. */
const UPGRADE_DELAY_MS = 400;
const PENDING_ROW_COUNT = 100;

export type DatabaseTableProps = {
  model: DatabaseTableModel;
  name: string;
  titleColumnId?: string;
  isUnsavedRow?: (rowId: string) => boolean;
  onRowFocus?: (rowId: string | undefined) => void;
  onLoadMore?: () => void;
  hasMoreRows?: boolean;
  onCellFocus?: (cell: DatabaseCellFocus | undefined) => void;
  remoteUsers?: DatabaseCellPresence[];
  /** Scrolled into view and briefly tinted, e.g. the target of a relation. */
  highlightRowId?: string;
  resizable?: boolean;
  canEdit: boolean;
  pending: boolean;
  addColumn?: JSX.Element;
  emptyState?: JSX.Element;
  preview?: {
    recordCount: number;
    blankRowId: string;
    footer: JSX.Element;
  };
  controlsRef?: (controls: DatabaseTableControls) => void;
  renderCell: (
    row: Accessor<DatabaseRow>,
    column: Accessor<DatabaseViewColumn>,
    options?: GridCellEditorOptions
  ) => JSX.Element;
  /** What a cell shows while the grid scrolls, before `renderCell` mounts. */
  renderCellPreview?: (
    row: Accessor<DatabaseRow>,
    column: Accessor<DatabaseViewColumn>,
    wrap: Accessor<boolean>
  ) => JSX.Element;
  /** A row's name, as its title cell shows it, for its Open button. */
  renderRowName: (row: Accessor<DatabaseRow>) => JSX.Element;
  /** Whether an edit to the cell is queued or saving. */
  cellPending?: (rowId: string, columnId: string) => boolean;
  /** Columns whose text wraps onto more lines, by id. */
  wraps?: Record<string, boolean>;
  /** Turns a column's text wrapping on or off, where the view can change. */
  onWrapColumn?: (columnId: string, wrap: boolean) => void;
  onOpen: (rowId: string) => void;
  onDuplicate?: (rowId: string) => Promise<boolean>;
  onRequestDelete?: (rowId: string) => void;
  onClearCells?: (rowIds: string[], columnIds: string[]) => Promise<boolean>;
  relationTables?: DatabaseRelationTargets;
  columnCasts?: DatabaseColumnCastsSource;
  onChangeColumnType?: (
    columnId: string,
    change: DatabaseColumnTypeChange
  ) => DatabaseSchemaChange;
  onConvertColumn?: (
    columnId: string,
    conversion: DatabaseColumnConversion
  ) => DatabaseSchemaChange<string>;
  onDeleteColumn?: (columnId: string) => DatabaseSchemaChange;
  onReorderColumn?: (
    columnId: string,
    targetId: string,
    edge: 'before' | 'after'
  ) => Promise<void>;
  onRenameColumn?: (
    columnId: string,
    name: string,
    previousName: string
  ) => DatabaseSchemaChange;
  onMove?: (columnId: string, direction: 'left' | 'right') => void;
  onInsertColumn?: (columnId: string, side: 'left' | 'right') => void;
};

export function DatabaseTable(props: DatabaseTableProps) {
  const ids = createUniqueId();
  const columns = () => props.model.visibleColumns();
  const rows = () => props.model.rows();
  const compact = () => !!props.preview;
  const newRowColumn = createMemo(() =>
    compact() ? columns().find(canEditCell)?.id : undefined
  );
  const wraps = (columnId: string) => props.wraps?.[columnId] ?? false;
  /** The shown columns whose text wraps, so rows take their content's height. */
  const wrapped = createMemo(() =>
    columns()
      .filter((column) => wraps(column.id))
      .map((column) => column.id)
      // Reordering wrapped columns changes no row's height.
      .sort()
      .join(' ')
  );
  const wrapping = () => wrapped() !== '';
  const addColumn = children(() =>
    props.canEdit ? props.addColumn : undefined
  );
  const hasAddColumn = () =>
    addColumn
      .toArray()
      .some((child) => child != null && typeof child !== 'boolean');
  const summaryRows = createMemo(() =>
    rows().filter((row) => !props.isUnsavedRow?.(row.rowId))
  );
  let scrollContainer!: HTMLDivElement;
  let gridElement!: HTMLDivElement;
  const [header, setHeader] = createSignal<HTMLDivElement>();
  const headerSize = createElementSize(header);
  const [focusedRow, setFocusedRow] = createSignal<string>();
  let pendingFocus: { rowId: string; column: number } | undefined;
  /** The cell that last had focus and its row's place, for when a requested cell is gone. */
  let lastCell: { rowId: string; columnId: string; index: number } | undefined;
  const cellElement = (rowId: string, column: number) => {
    const index = selection.rowIndex().get(rowId);
    return gridElement?.querySelector<HTMLElement>(
      `[data-grid-row="${index}"][data-grid-column="${column}"]`
    );
  };
  const revealRow = (rowId: string) => {
    setFocusedRow(rowId);
    const index = selection.rowIndex().get(rowId);
    const item =
      index === undefined ? undefined : virtualizer.measurementsCache[index];
    // Before the grid mounts there is nothing to scroll.
    if (!item || !gridElement) return;
    // Rows start below the sticky header, which also covers the top of the viewport.
    const headerHeight = headerSize.height ?? 40;
    const summaryHeight =
      gridElement.querySelector<HTMLElement>('[data-grid-summary]')
        ?.offsetHeight ?? 0;
    if (item.start < scrollContainer.scrollTop + headerHeight)
      virtualizer.scrollToOffset(item.start - headerHeight);
    else if (
      item.end >
      scrollContainer.scrollTop + scrollContainer.clientHeight - summaryHeight
    )
      virtualizer.scrollToOffset(
        item.end + summaryHeight - scrollContainer.clientHeight
      );
  };
  const focusRequestedCell = () => {
    if (!pendingFocus) return;
    const { rowId, column } = pendingFocus;
    previewRows.get(rowId)?.upgrade();
    const cell = cellElement(rowId, column);
    if (!cell) return;
    pendingFocus = undefined;
    const columnId = columns()[column - 1]?.id;
    const editor = columnId ? control(rowId, columnId) : undefined;
    if (editor) {
      editor.focus();
      return;
    }
    (
      cell.querySelector<HTMLElement>('button, input, [tabindex]') ?? cell
    ).focus();
  };
  const columnReorder = createHorizontalReorder({
    order: () => columns().map((column) => column.id),
    getViewport: () => scrollContainer,
    enabled: () => props.canEdit,
    boundaryInViewport: true,
    previewMarker: 'data-column-drag-preview',
    indicatorLeft: (boundary) =>
      boundary - gridElement.getBoundingClientRect().left,
    onDrop: (columnId, targetId, edge) =>
      fireAndForget(
        props.onReorderColumn?.(columnId, targetId, edge),
        'database'
      ),
  });
  const headerRenames = new Map<string, () => void>();
  let requestedHeader: string | undefined;
  const renameRequestedHeader = () => {
    const rename = requestedHeader
      ? headerRenames.get(requestedHeader)
      : undefined;
    if (rename) {
      requestedHeader = undefined;
      queueMicrotask(rename);
    }
  };
  const controls = new Map<string, Map<string, GridCellControl>>();
  let pendingEdit:
    | { rowId: string; columnId: string; selectAll?: boolean }
    | undefined;
  const control = (rowId: string, columnId: string) =>
    controls.get(rowId)?.get(columnId);
  const editRequestedCell = () => {
    const request = pendingEdit;
    if (!request || !props.canEdit) return;
    previewRows.get(request.rowId)?.upgrade();
    // Mounting the upgraded row registers its editors, which may already have
    // opened this edit.
    if (pendingEdit !== request) return;
    const editor = control(request.rowId, request.columnId);
    if (!editor) return;
    const column = columns().findIndex(({ id }) => id === request.columnId) + 1;
    const cell = cellElement(request.rowId, column);
    if (!cell) return;
    pendingEdit = undefined;
    editor.edit(undefined, { selectAll: request.selectAll });
  };
  const register = (
    rowId: string,
    columnId: string,
    editor: GridCellControl | undefined
  ) => {
    if (!editor) {
      const row = controls.get(rowId);
      row?.delete(columnId);
      if (!row?.size) controls.delete(rowId);
      return;
    }
    let row = controls.get(rowId);
    if (!row) {
      row = new Map();
      controls.set(rowId, row);
    }
    row.set(columnId, editor);
    editRequestedCell();
    queueMicrotask(focusRequestedCell);
  };
  const navigate = (rowId: string, columnId: string, direction: 1 | -1) => {
    if (!props.canEdit) return false;
    const editableColumns = columns().filter(canEditCell);
    const rowIndex = rows().findIndex((row) => row.rowId === rowId);
    const columnIndex = editableColumns.findIndex(
      (column) => column.id === columnId
    );
    if (rowIndex < 0 || columnIndex < 0 || !editableColumns.length)
      return false;
    const nextIndex =
      rowIndex * editableColumns.length + columnIndex + direction;
    if (nextIndex < 0 || nextIndex >= rows().length * editableColumns.length)
      return false;
    const row = rows()[Math.floor(nextIndex / editableColumns.length)];
    const column = editableColumns[nextIndex % editableColumns.length];
    pendingEdit = { rowId: row.rowId, columnId: column.id };
    revealRow(row.rowId);
    editRequestedCell();
    return true;
  };
  const navigateRow = (rowId: string, columnId: string, direction: 1 | -1) => {
    if (!props.canEdit) return false;
    const column = columns().find((candidate) => candidate.id === columnId);
    const rowIndex = rows().findIndex((row) => row.rowId === rowId);
    const row = rows()[rowIndex + direction];
    if (rowIndex < 0 || !row || !column || !canEditCell(column)) return false;
    pendingEdit = { rowId: row.rowId, columnId, selectAll: false };
    revealRow(row.rowId);
    editRequestedCell();
    return true;
  };
  let announcedCell: DatabaseCellFocus | undefined;
  const announceCell = (cell: DatabaseCellFocus | undefined) => {
    if (
      cell?.rowId === announcedCell?.rowId &&
      cell?.columnId === announcedCell?.columnId &&
      cell?.endRowId === announcedCell?.endRowId &&
      cell?.endColumnId === announcedCell?.endColumnId &&
      cell?.editing === announcedCell?.editing
    )
      return;
    announcedCell = cell;
    props.onCellFocus?.(cell);
  };
  const cellAt = (
    target: EventTarget | null
  ): DatabaseCellFocus | undefined => {
    if (!(target instanceof HTMLElement)) return undefined;
    const cell = target.closest<HTMLElement>('[data-grid-cell]');
    const rowId =
      cell?.closest<HTMLElement>('[data-grid-row-id]')?.dataset.gridRowId;
    if (!cell || !rowId) return undefined;
    const column = columns()[Number(cell.dataset.gridColumn) - 1];
    return {
      rowId,
      columnId: column?.id,
      editing: target.matches(EDITOR_FIELDS),
    };
  };
  const selection = createCellSelection({
    rows: () => rows().map((row) => row.rowId),
    columns: () => columns().map((column) => column.id),
    cellAt: (target) => {
      if (!(target instanceof Element) || !gridElement?.contains(target))
        return;
      const cell = cellAt(target);
      return cell?.columnId && !props.isUnsavedRow?.(cell.rowId)
        ? { rowId: cell.rowId, columnId: cell.columnId }
        : undefined;
    },
    canSelectRow: (rowId) => !props.isUnsavedRow?.(rowId),
    focus: () => gridElement.focus({ preventScroll: true }),
    // The corner may be in a row the virtualizer hasn't mounted yet.
    focusCell: (cell) => {
      pendingFocus = {
        rowId: cell.rowId,
        column: selection.columnIndex().get(cell.columnId)! + 1,
      };
      revealRow(cell.rowId);
      focusRequestedCell();
      queueMicrotask(focusRequestedCell);
    },
    onChange: (range) =>
      announceCell(
        range
          ? {
              ...range.anchor,
              endRowId: range.focus.rowId,
              endColumnId: range.focus.columnId,
              editing: false,
            }
          : undefined
      ),
    onClear:
      props.canEdit && props.onClearCells
        ? (rows, columns) => props.onClearCells!(rows, columns)
        : undefined,
  });
  const rowIds = createMemo(() => [...selection.rowIndex().keys()]);
  // One menu for every row: right-click (or a long press) picks its row and cell.
  const [contextTarget, setContextTarget] = createSignal<{
    rowId: string;
    columnId?: string;
  }>();
  const contextRowId = () => contextTarget()?.rowId ?? '';
  const keptRows = createMemo(() =>
    [
      ...new Set([focusedRow(), contextTarget()?.rowId, props.highlightRowId]),
    ].flatMap((rowId) => {
      const index =
        rowId === undefined ? undefined : selection.rowIndex().get(rowId);
      return index === undefined ? [] : [index];
    })
  );
  // Placeholder rows past the loaded ones, so a fast scroll lands on rows that
  // fill in rather than on empty space while the next page loads.
  const pendingRows = () => (props.hasMoreRows ? PENDING_ROW_COUNT : 0);
  const [rowHeight, setRowHeight] = createSignal(
    compact() ? TABLE_PREVIEW_ROW_HEIGHT : DATABASE_ROW_HEIGHT
  );
  // Rows mounted mid-scroll, or out of view, render cell previews. Once
  // scrolling settles, the ones in view turn live, nearest the middle first and
  // within a per-frame budget, so a pause between flicks doesn't stall the next
  // one. Rows out of view stay previews: they look the same, and repainting
  // them would discard the tiles the compositor shows on the next flick.
  const [scrolling, setScrolling] = createSignal(false);
  const previewRows = new Map<
    string,
    { index: () => number; upgrade: () => void }
  >();
  let upgradeFrame: number | undefined;
  const inView = (index: number) => {
    const range = virtualizer.range;
    return !range || (index >= range.startIndex && index <= range.endIndex);
  };
  const upgradePreviews = () => {
    upgradeFrame = undefined;
    if (scrolling()) return;
    const range = virtualizer.range;
    const middle = range ? (range.startIndex + range.endIndex) / 2 : 0;
    const visible = [...previewRows.values()]
      .filter((row) => inView(row.index()))
      .sort(
        (a, b) => Math.abs(a.index() - middle) - Math.abs(b.index() - middle)
      );
    const deadline = performance.now() + UPGRADE_BUDGET_MS;
    for (const row of visible) {
      if (performance.now() > deadline) {
        upgradeFrame = requestAnimationFrame(upgradePreviews);
        return;
      }
      row.upgrade();
    }
  };
  // A repainted row discards its tiles, so upgrading as a flick starts would
  // leave the compositor nothing to show for a frame.
  const scheduleUpgrades = debounce(() => {
    if (!scrolling() && upgradeFrame === undefined)
      upgradeFrame = requestAnimationFrame(upgradePreviews);
  }, UPGRADE_DELAY_MS);
  const changeScrolling = (isScrolling: boolean) => {
    setScrolling(isScrolling);
    if (isScrolling) scheduleUpgrades.clear();
    else scheduleUpgrades();
  };
  /** Rows in view while idle, and rows a focus or edit is waiting for. */
  const mountsLive = (rowId: string, index: number) =>
    compact() ||
    (!scrolling() && inView(index)) ||
    pendingFocus?.rowId === rowId ||
    pendingEdit?.rowId === rowId;
  onCleanup(() => {
    if (upgradeFrame !== undefined) cancelAnimationFrame(upgradeFrame);
  });
  let rowHeightMeasured = false;
  /** Row sizes measured before the first one resets every row's estimate. */
  let firstSizes: Map<string, number> | undefined;
  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    get count() {
      return rowIds().length + pendingRows();
    },
    get getItemKey() {
      const ids = rowIds();
      return (index: number) => ids[index] ?? index;
    },
    getScrollElement: () => scrollContainer,
    get scrollMargin() {
      return headerSize.height ?? 40;
    },
    // Unmeasured rows take the first measured row's height, so rows mount
    // where they stay instead of shifting every row below them as they load.
    get estimateSize() {
      const height = rowHeight();
      return () => height;
    },
    // Only the ResizeObserver measures: a synchronous read per new row forces
    // a layout on every scroll frame. A grid without layout (a hidden pane)
    // measures 0; keep the estimate so every row doesn't mount at once.
    measureElement: (element, entry, instance) => {
      const size = entry
        ? measureElement(element, entry, instance)
        : instance.itemSizeCache.get(
            instance.options.getItemKey(instance.indexFromElement(element))
          );
      if (entry && size && !rowHeightMeasured) {
        rowHeightMeasured = true;
        // The first batch of rows measured sets the estimate: its shortest
        // row, so one with wrapped text doesn't make every row tall.
        firstSizes = new Map();
        queueMicrotask(() => {
          const measured = firstSizes ?? new Map<string, number>();
          firstSizes = undefined;
          const base = Math.min(...measured.values());
          if (!Number.isFinite(base) || base === rowHeight()) return;
          setRowHeight(base);
          // Rows mounted before this were cached at the old estimate;
          // correcting them one by one would move every row below each, many
          // times over. The reset drops this batch's sizes too, and their
          // rows won't resize again: put back the ones of another height.
          instance.measure();
          for (const [rowId, rowSize] of measured) {
            const index = selection.rowIndex().get(rowId);
            if (index !== undefined && rowSize !== base)
              instance.resizeItem(index, rowSize);
          }
        });
      }
      if (entry && size && firstSizes) {
        const key = instance.options.getItemKey(
          instance.indexFromElement(element)
        );
        if (typeof key === 'string') firstSizes.set(key, size);
      }
      return size || rowHeight();
    },
    // The compositor scrolls while the main thread mounts rows, so mount well
    // ahead in the scroll direction and a good way behind.
    overscan: 0,
    onChange: (instance) => changeScrolling(instance.isScrolling),
    get rangeExtractor() {
      const kept = keptRows();
      return (range: Range) => {
        const backward = virtualizer.scrollDirection === 'backward';
        const window = defaultRangeExtractor({
          ...range,
          startIndex: Math.max(
            0,
            range.startIndex - (backward ? ROWS_AHEAD : ROWS_BEHIND)
          ),
          endIndex: Math.min(
            range.count - 1,
            range.endIndex + (backward ? ROWS_BEHIND : ROWS_AHEAD)
          ),
        });
        return [...new Set([...window, ...kept])].sort((a, b) => a - b);
      };
    },
  });
  // The adapter reconciles items by index; copies let rows key by record.
  // Wrapping a column on or off changes the height of rows out of view too,
  // which keep their old sizes until they mount again: forget them all, and
  // put back the sizes of the rows mounted now.
  createEffect(
    on(
      wrapped,
      () => {
        const mounted = [...virtualizer.elementsCache.values()].filter(
          (element) => element.isConnected
        );
        virtualizer.measure();
        for (const element of mounted) {
          // A hidden pane lays nothing out; its rows keep the estimate.
          const height = Math.round(element.getBoundingClientRect().height);
          if (height > 0)
            virtualizer.resizeItem(
              virtualizer.indexFromElement(element),
              height
            );
        }
      },
      { defer: true }
    )
  );
  const virtualItems = () =>
    virtualizer.getVirtualItems().map((item) => ({ ...item }));
  // Empty row lines around the mounted rows, anchored on one of them, so a
  // frame that outruns mounting shows grid rows instead of bare panel. Steps
  // keep it from repainting every frame; one as tall as the table made
  // Firefox drop a quarter of its scroll frames.
  const rowLines = createMemo(
    () => {
      if (compact()) return undefined;
      const items = virtualizer.getVirtualItems();
      const first = items[0];
      const last = items.at(-1);
      if (!first || !last) return undefined;
      const height = rowHeight();
      const start = Math.max(
        0,
        Math.floor(first.index / ROW_LINES_STEP - 1) * ROW_LINES_STEP
      );
      const end = Math.min(
        virtualizer.options.count,
        Math.ceil(last.index / ROW_LINES_STEP + 1) * ROW_LINES_STEP
      );
      return {
        top:
          first.start -
          virtualizer.options.scrollMargin -
          (first.index - start) * height,
        height: (end - start) * height,
        rowHeight: height,
      };
    },
    undefined,
    {
      equals: (a, b) =>
        a?.top === b?.top &&
        a?.height === b?.height &&
        a?.rowHeight === b?.rowHeight,
    }
  );
  createEffect(() => {
    // Reruns as the mounted rows change; the range is the rows in view.
    const lastMounted = virtualizer.getVirtualItems().at(-1);
    const lastInView = virtualizer.range?.endIndex;
    if (
      props.hasMoreRows &&
      lastMounted &&
      lastInView !== undefined &&
      lastInView >= rowIds().length - PREFETCH_ROW_COUNT &&
      !props.isUnsavedRow?.(focusedRow() ?? '')
    )
      untrack(() => props.onLoadMore?.());
  });
  props.controlsRef?.({
    editCell: (rowId, columnId) => {
      pendingEdit = { rowId, columnId };
      revealRow(rowId);
      editRequestedCell();
    },
    focusCell: (cell, leaving) => {
      const shown = rows().filter((row) => row.rowId !== leaving);
      const index =
        lastCell &&
        (selection.rowIndex().get(lastCell.rowId) ?? lastCell.index);
      const inPlace =
        index === undefined
          ? undefined
          : shown[Math.min(index, shown.length - 1)];
      const inView =
        shown[Math.min(virtualizer.range?.startIndex ?? 0, shown.length - 1)];
      const firstColumn = columns()[0]?.id;
      const at = (rowId?: string, columnId?: string) =>
        rowId && columnId ? { rowId, columnId } : undefined;
      // Arrow keys move only from a cell, so fall back to one the table still shows.
      const target = [
        cell,
        lastCell,
        at(inPlace?.rowId, lastCell?.columnId),
        at(inPlace?.rowId, firstColumn),
        at(inView?.rowId, firstColumn),
      ].find(
        (candidate) =>
          candidate &&
          candidate.rowId !== leaving &&
          selection.rowIndex().has(candidate.rowId) &&
          selection.columnIndex().has(candidate.columnId)
      );
      const column = target && selection.columnIndex().get(target.columnId);
      if (!target || column === undefined) {
        gridElement.focus({ preventScroll: true });
        return;
      }
      pendingFocus = { rowId: target.rowId, column: column + 1 };
      revealRow(target.rowId);
      focusRequestedCell();
      queueMicrotask(focusRequestedCell);
    },
    renameColumn: (columnId) => {
      requestedHeader = columnId;
      renameRequestedHeader();
    },
  });
  createEffect(
    on(
      () => props.highlightRowId,
      (rowId) => {
        if (rowId) revealRow(rowId);
      }
    )
  );
  const remoteRanges = createMemo(() =>
    (props.remoteUsers ?? []).flatMap((user) => {
      if (!user.rowId || !user.columnId) return [];
      const bounds = cellRangeBounds(
        {
          anchor: { rowId: user.rowId, columnId: user.columnId },
          focus: {
            rowId: user.endRowId ?? user.rowId,
            columnId: user.endColumnId ?? user.columnId,
          },
        },
        selection.rowIndex(),
        selection.columnIndex()
      );
      return bounds ? [{ user, bounds }] : [];
    })
  );
  const presenceAt = (rowId: string, columnId: string) => {
    const row = selection.rowIndex().get(rowId)!;
    const column = selection.columnIndex().get(columnId)!;
    return remoteRanges().filter(
      ({ bounds }) =>
        row >= bounds.top &&
        row <= bounds.bottom &&
        column >= bounds.left &&
        column <= bounds.right
    );
  };
  // Every row lays out on this one track list.
  const template = createMemo(() =>
    databaseTableTracks(
      columns().map((column) => props.model.width(column.id)),
      hasAddColumn(),
      compact()
    )
  );
  function moveFocus(event: KeyboardEvent) {
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey
    )
      return;
    const target = event.target;
    if (
      !(target instanceof HTMLElement) ||
      target.closest(
        'input:not([type="checkbox"]), textarea, [contenteditable="true"], [role="menu"]'
      )
    )
      return;
    const cell = target.closest<HTMLElement>('[data-grid-cell]');
    const grid = cell?.closest<HTMLElement>('[data-grid]');
    if (!cell || !grid) return;
    if (
      (event.key === 'Delete' || event.key === 'Backspace') &&
      props.canEdit &&
      props.onClearCells
    ) {
      const row = rows()[Number(cell.dataset.gridRow)];
      const column = columns()[Number(cell.dataset.gridColumn) - 1];
      if (!row || !column || !canEditCell(column)) return;
      event.preventDefault();
      event.stopPropagation();
      fireAndForget(props.onClearCells([row.rowId], [column.id]), 'database');
      return;
    }
    if (
      event.key === 'ContextMenu' ||
      (event.shiftKey && event.key === 'F10')
    ) {
      event.preventDefault();
      event.stopPropagation();
      const bounds = cell.getBoundingClientRect();
      target.dispatchEvent(
        new MouseEvent('contextmenu', {
          bubbles: true,
          cancelable: true,
          clientX: bounds.left + 8,
          clientY: bounds.bottom,
        })
      );
      return;
    }
    const deltas: Record<string, [number, number]> = {
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1],
    };
    const delta = deltas[event.key];
    if (!delta) return;
    const rowIndex = Number(cell.dataset.gridRow) + delta[0];
    const columnIndex = Number(cell.dataset.gridColumn) + delta[1];
    const next = grid.querySelector<HTMLElement>(
      `[data-grid-row="${rowIndex}"][data-grid-column="${columnIndex}"]`
    );
    event.preventDefault();
    event.stopPropagation();
    const row = rows()[rowIndex];
    const column = columns()[columnIndex - 1];
    if (!row || columnIndex < 0 || columnIndex > columns().length) return;
    const editDraft =
      delta[0] === 1 &&
      props.canEdit &&
      column &&
      canEditCell(column) &&
      props.isUnsavedRow?.(row.rowId);
    // A preview row has no fields until it turns live.
    if (!next || previewRows.has(row.rowId)) {
      if (editDraft) pendingEdit = { rowId: row.rowId, columnId: column.id };
      else pendingFocus = { rowId: row.rowId, column: columnIndex };
      revealRow(row.rowId);
      editRequestedCell();
      queueMicrotask(focusRequestedCell);
      return;
    }
    const nextControl =
      row && column ? control(row.rowId, column.id) : undefined;
    // Stepping down onto the new-record row starts typing there, like a spreadsheet.
    if (nextControl && editDraft) nextControl.edit();
    else if (nextControl) nextControl.focus();
    else
      (
        next.querySelector<HTMLElement>('button, input, [tabindex]') ?? next
      ).focus();
  }
  const rowButtons = new Map<string, HTMLButtonElement>();
  let afterClose: (() => void) | undefined;
  const deferAction = (action: () => void) => {
    afterClose = action;
  };
  const contextField = () =>
    columns().find((column) => column.id === contextTarget()?.columnId);
  const renameField = () =>
    columns().find(
      (column) => column.id === props.titleColumnId && canEditCell(column)
    );
  /** Note the row and cell a context menu opens for; false when it is not for a row. */
  const captureContext = (target: EventTarget | null): boolean => {
    if (
      !(target instanceof HTMLElement) ||
      target.closest(
        'input:not([type="checkbox"]), textarea, [contenteditable="true"], a[href]'
      )
    )
      return false;
    const rowId =
      target.closest<HTMLElement>('[data-grid-row-id]')?.dataset.gridRowId;
    if (!rowId) return false;
    setContextTarget({ rowId, columnId: cellAt(target)?.columnId });
    return true;
  };
  return (
    <DragDropProvider
      collisionDetector={columnReorder.collisionDetector}
      onDragStart={columnReorder.onDragStart}
      onDragEnd={columnReorder.onDragEnd}
    >
      <DragSessionSensors
        getViewport={() => scrollContainer}
        axis="x"
        onCancel={columnReorder.cancel}
      />
      <div
        ref={scrollContainer}
        class="@container/database-grid min-h-0 flex-1 overflow-auto overscroll-x-none scroll-py-10"
        // A compact table sits on the page without a card: its own frame,
        // header fill, and lines set it apart from the text around it.
        classList={{ 'rounded-lg border border-ink/12': compact() }}
      >
        <div
          ref={(grid) => {
            gridElement = grid;
            // Closed select triggers also use arrows. The grid owns those keys
            // until an editor or its menu has opened.
            const navigateArrows = (event: KeyboardEvent) => {
              selection.keyDown(event);
              if (event.defaultPrevented) return;
              if (event.key.startsWith('Arrow')) moveFocus(event);
            };
            grid.addEventListener('keydown', navigateArrows, true);
            grid.addEventListener('pointerdown', selection.pointerDown, true);
            grid.addEventListener('click', selection.click, true);
            onCleanup(() => {
              grid.removeEventListener(
                'pointerdown',
                selection.pointerDown,
                true
              );
              grid.removeEventListener('click', selection.click, true);
            });
            onCleanup(() =>
              grid.removeEventListener('keydown', navigateArrows, true)
            );
          }}
          role="grid"
          tabIndex={-1}
          aria-multiselectable="true"
          aria-label={props.name}
          aria-rowcount={
            props.hasMoreRows ? -1 : rows().length + (compact() ? 1 : 2)
          }
          aria-colcount={columns().length + 1 + Number(hasAddColumn())}
          data-grid
          data-owns-arrow-keys
          data-grid-saved-rows={summaryRows().length}
          class="relative flex min-h-full min-w-fit flex-col"
          onKeyDown={moveFocus}
          onFocusIn={(event) => {
            const rowId =
              event.target instanceof HTMLElement
                ? event.target.closest<HTMLElement>('[data-grid-row-id]')
                    ?.dataset.gridRowId
                : undefined;
            if (rowId) {
              setFocusedRow(rowId);
              props.onRowFocus?.(rowId);
            }
            const cell = cellAt(event.target);
            const index = cell && selection.rowIndex().get(cell.rowId);
            if (cell?.columnId && index !== undefined)
              lastCell = { rowId: cell.rowId, columnId: cell.columnId, index };
            if (!selection.range()) announceCell(cell);
          }}
          onFocusOut={(event) => {
            const grid = event.currentTarget;
            queueMicrotask(() => {
              const active = document.activeElement;
              if (
                !(active instanceof HTMLElement) ||
                active === document.body ||
                grid.contains(active) ||
                active.closest('[role="menu"]')
              )
                return;
              props.onRowFocus?.(undefined);
              if (active.closest(PORTALED_EDITORS) && announcedCell)
                announceCell({ ...announcedCell, editing: true });
              else {
                selection.clear();
                announceCell(undefined);
              }
            });
          }}
        >
          <div
            ref={setHeader}
            role="row"
            aria-rowindex={1}
            class="sticky top-0 z-1 grid border-b"
            classList={{
              'min-h-10 border-edge-muted bg-panel': !compact(),
              'h-9 border-ink/12 bg-ink/5': compact(),
            }}
            style={{ 'grid-template-columns': template() }}
          >
            <div
              role="columnheader"
              aria-label="Open record"
              class="flex items-center justify-center text-[10px] text-ink-placeholder"
              classList={{
                'sticky left-0 z-1 border-r border-edge-muted/50 bg-panel':
                  !compact(),
                'border-r border-ink/12': compact(),
              }}
            >
              <Show when={!compact()}>#</Show>
            </div>
            <Key each={props.model.table.getFlatHeaders()} by="id">
              {(header) => {
                const column = () => header().column.columnDef.meta!;
                return (
                  <DraggableColumnHeader
                    onEnter={() => {
                      const row = rows()[0];
                      if (!row || !canEditCell(column())) return;
                      pendingEdit = {
                        rowId: row.rowId,
                        columnId: column().id,
                        selectAll: false,
                      };
                      revealRow(row.rowId);
                      editRequestedCell();
                    }}
                    registerRename={(rename) => {
                      if (rename) headerRenames.set(column().id, rename);
                      else headerRenames.delete(column().id);
                      renameRequestedHeader();
                    }}
                    canDrag={props.canEdit && !!props.onReorderColumn}
                    compact={compact()}
                    onDragStart={columnReorder.start}
                    relationTables={props.relationTables}
                    columnCasts={props.columnCasts}
                    onChangeType={props.onChangeColumnType}
                    onConvert={props.onConvertColumn}
                    onDelete={props.onDeleteColumn}
                    column={column()}
                    tableColumns={props.model.allColumns()}
                    sortDirection={header().column.getIsSorted() || undefined}
                    resizeHandle={
                      props.resizable ? (
                        <div
                          role="separator"
                          aria-orientation="vertical"
                          aria-label={`Resize ${column().name}`}
                          class="absolute top-0 right-0 z-1 h-full w-1.5 cursor-col-resize touch-none hover:bg-accent/40"
                          onMouseDown={(event) =>
                            props.model.resize(header(), event)
                          }
                          // Native listeners keep touch hit-testing on this narrow
                          // handle and let touchstart prevent browser gestures.
                          on:touchstart={(event) =>
                            props.model.resize(header(), event)
                          }
                          on:click={(event) => event.stopPropagation()}
                          onDblClick={(event) => event.stopPropagation()}
                        />
                      ) : undefined
                    }
                    canRename={props.canEdit}
                    onRename={props.onRenameColumn}
                    onSort={props.model.sort}
                    wrap={wraps(column().id)}
                    onWrap={props.onWrapColumn}
                    onMove={props.onMove}
                    onInsert={props.onInsertColumn}
                    canMoveLeft={!header().column.getIsFirstColumn()}
                    canMoveRight={!header().column.getIsLastColumn()}
                  />
                );
              }}
            </Key>
            <Show when={hasAddColumn()}>
              <div
                role="columnheader"
                class="flex items-center"
                classList={{
                  'justify-start px-2': !compact() || !columns().length,
                  'justify-center': compact() && !!columns().length,
                }}
              >
                {addColumn()}
              </div>
            </Show>
          </div>
          <ContextMenu>
            <ContextMenu.Trigger as="div" class="contents">
              <div
                class="contents"
                // Runs before the menu's own handler: it picks the row and
                // cell the menu is for, or lets the browser's menu through.
                onContextMenu={(event) => {
                  if (!captureContext(event.target)) event.stopPropagation();
                }}
                onPointerDown={(event) => {
                  if (event.pointerType !== 'mouse')
                    captureContext(event.target);
                }}
              >
                {/* Keep unchanged records and their editors mounted across reads. */}
                {/* A fast scroll can outrun mounting rows; the compositor then
                    shows the column lines and the row lines below. */}
                <div
                  class="relative grid shrink-0"
                  classList={{ 'bg-panel': !compact() }}
                  style={{
                    height: `${virtualizer.getTotalSize()}px`,
                    'grid-template-columns': template(),
                  }}
                >
                  <div
                    aria-hidden="true"
                    class="border-r"
                    classList={{
                      'border-edge-muted/40': !compact(),
                      'border-ink/12': compact(),
                    }}
                  />
                  <Show when={rowLines()}>
                    {(lines) => (
                      <div
                        aria-hidden="true"
                        class="pointer-events-none absolute inset-x-0 top-0"
                        style={{
                          transform: `translateY(${Math.max(0, lines().top)}px)`,
                          height: `${lines().height}px`,
                          'background-image':
                            'linear-gradient(to bottom, transparent calc(100% - 1px), color-mix(in srgb, var(--color-edge-muted) 60%, transparent) 0)',
                          'background-size': `100% ${lines().rowHeight}px`,
                        }}
                      />
                    )}
                  </Show>
                  <For each={columns()}>
                    {() => (
                      <div
                        aria-hidden="true"
                        class="border-r"
                        classList={{
                          'border-edge-muted/40': !compact(),
                          'border-ink/12': compact(),
                        }}
                      />
                    )}
                  </For>
                  <Key each={virtualItems()} by={(item) => item.key}>
                    {(item) => {
                      const rowId = item().key;
                      // Items are fresh copies on every scroll update; memos keep
                      // a row's bindings from rerunning unless its place changed.
                      const index = createMemo(() => item().index);
                      const offset = createMemo(
                        () => item().start - virtualizer.options.scrollMargin
                      );
                      const position = () => ({
                        transform: `translateY(${offset()}px)`,
                      });
                      if (typeof rowId !== 'string')
                        return (
                          <div
                            aria-hidden="true"
                            data-grid-pending-row
                            class="absolute inset-x-0 top-0 grid border-b border-edge-muted/60"
                            style={{
                              ...position(),
                              height: `${rowHeight()}px`,
                              'grid-template-columns': template(),
                            }}
                          >
                            <div class="sticky left-0 z-1 border-r border-edge-muted/40 bg-panel" />
                            <For each={columns()}>
                              {() => (
                                <div class="flex items-center border-r border-edge-muted/40 px-2">
                                  <span class="h-2 w-1/2 rounded-full bg-hover" />
                                </div>
                              )}
                            </For>
                          </div>
                        );
                      const initial = rows()[index()];
                      const row = createMemo(
                        () =>
                          rows()[selection.rowIndex().get(rowId)!] ?? initial
                      );
                      const highlighted = () =>
                        props.highlightRowId === row().rowId;
                      // The frame closes the last row of a compact table.
                      const closesTable = () =>
                        compact() && index() === virtualizer.options.count - 1;
                      const hostsLabels = () =>
                        remoteRanges().some(
                          ({ bounds }) => bounds.top === index()
                        );
                      const [topInView, setTopInView] = createSignal(true);
                      const [live, setLive] = createSignal(
                        !props.renderCellPreview || mountsLive(rowId, index())
                      );
                      if (!live()) {
                        previewRows.set(rowId, {
                          index,
                          upgrade: () => {
                            previewRows.delete(rowId);
                            setLive(true);
                          },
                        });
                        onCleanup(() => previewRows.delete(rowId));
                        scheduleUpgrades();
                      }
                      return (
                        <div
                          ref={(element: HTMLDivElement) => {
                            // Observed once `data-index` is set; sizes are cached by record.
                            queueMicrotask(() =>
                              virtualizer.measureElement(element)
                            );
                            createEffect(
                              on(highlighted, (isHighlighted) => {
                                if (!isHighlighted) return;
                                element.scrollIntoView({ block: 'nearest' });
                                const first = columns()[0];
                                if (first)
                                  control(row().rowId, first.id)?.focus();
                              })
                            );
                          }}
                          role="row"
                          data-index={index()}
                          data-grid-row-id={row().rowId}
                          data-highlighted={highlighted() ? '' : undefined}
                          aria-rowindex={index() + 2}
                          // Opaque, with its tints layered on top: a row taller
                          // than the row lines beneath it would show them through.
                          class="group absolute inset-x-0 top-0 grid border-b hover:bg-linear-to-b hover:from-hover/50 hover:to-hover/50"
                          classList={{
                            'min-h-10 border-edge-muted/60 bg-panel':
                              !compact(),
                            'border-ink/12': compact() && !closesTable(),
                            'border-transparent': closesTable(),
                            'grid-rows-[minmax(0,1fr)]': compact(),
                            'bg-linear-to-b from-accent/15 to-accent/15':
                              highlighted(),
                            // Its presence labels paint over the sticky header
                            // while the row's top edge is in view.
                            'z-2': hostsLabels() && topInView(),
                          }}
                          style={{
                            ...position(),
                            // A preview keeps the live row's height, so rows
                            // below don't move when it turns live. Wrapped
                            // text sets its own height, in a preview as live;
                            // otherwise a compact table's rows keep theirs.
                            height:
                              wrapping() || (live() && !compact())
                                ? undefined
                                : `${rowHeight()}px`,
                            'grid-template-columns': template(),
                          }}
                          // A touch may start a swipe; turning the row live then
                          // would repaint it as the scroll begins. Taps click.
                          onPointerDown={(event) => {
                            if (event.pointerType !== 'touch')
                              previewRows.get(rowId)?.upgrade();
                          }}
                          onClick={() => previewRows.get(rowId)?.upgrade()}
                        >
                          <Show when={hostsLabels()}>
                            <TopEdgeInView
                              root={scrollContainer}
                              header={header()}
                              onChange={setTopInView}
                            />
                          </Show>
                          <div
                            role="gridcell"
                            aria-colindex={1}
                            tabindex={-1}
                            // Opaque so cells scrolled beneath it stay hidden; the
                            // overlay repeats the row's hover and highlight tint.
                            class="flex items-center justify-center outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ink/50"
                            classList={{
                              'sticky left-0 z-1 border-r border-edge-muted/40 bg-panel before:pointer-events-none before:absolute before:inset-0 group-hover:before:bg-hover/50 group-data-highlighted:before:bg-accent/15':
                                !compact(),
                            }}
                            data-grid-cell
                            data-grid-row={index()}
                            data-grid-column={0}
                          >
                            <Show
                              when={!props.isUnsavedRow?.(row().rowId)}
                              fallback={
                                <Show when={!compact()}>
                                  <span class="text-[10px] tabular-nums text-ink-placeholder">
                                    {index() + 1}
                                  </span>
                                </Show>
                              }
                            >
                              <button
                                ref={(button) => {
                                  rowButtons.set(rowId, button);
                                  queueMicrotask(focusRequestedCell);
                                  onCleanup(() => {
                                    if (rowButtons.get(rowId) === button)
                                      rowButtons.delete(rowId);
                                  });
                                }}
                                type="button"
                                class="relative grid size-7 place-items-center rounded text-[10px] tabular-nums text-ink-placeholder outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-ink/50"
                                id={`${ids}-open-${rowId}`}
                                aria-label="Open"
                                aria-labelledby={`${ids}-open-${rowId} ${ids}-name-${rowId}`}
                                title="Open record"
                                onClick={() => props.onOpen(row().rowId)}
                              >
                                <span class="group-hover:opacity-0 group-focus-within:opacity-0">
                                  {index() + 1}
                                </span>
                                <ArrowSquareOutIcon class="absolute size-3.5 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100" />
                                <span
                                  id={`${ids}-name-${rowId}`}
                                  class="sr-only"
                                >
                                  {props.renderRowName(row)}
                                </span>
                              </button>
                            </Show>
                          </div>
                          <Key each={columns()} by="id">
                            {(column, columnIndex) => {
                              const columnId = column().id;
                              const presence = () =>
                                presenceAt(row().rowId, column().id);
                              const blankRow = () =>
                                rowId === props.preview?.blankRowId;
                              const newRowCell = () =>
                                blankRow() && columnId === newRowColumn();
                              // Named at the selection's top-right cell.
                              const labelled = () =>
                                presence()
                                  .filter(
                                    ({ bounds }) =>
                                      bounds.top === index() &&
                                      bounds.right === columnIndex()
                                  )
                                  .map(({ user }) => user);
                              const saving = createMemo(
                                () => !!props.cellPending?.(rowId, columnId)
                              );
                              return (
                                <div
                                  role="gridcell"
                                  aria-selected={selection.contains(
                                    index(),
                                    columnIndex()
                                  )}
                                  aria-busy={saving() || undefined}
                                  aria-colindex={columnIndex() + 2}
                                  tabindex={-1}
                                  class="relative grid min-w-0 border-r px-0.5 outline-none focus-within:ring-1 focus-within:ring-inset focus-within:ring-ink/30 focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ink/30"
                                  classList={{
                                    'border-edge-muted/40 py-0.5': !compact(),
                                    // The column lines beneath the rows draw it.
                                    'border-transparent': compact(),
                                    // Sized and inked like the column names: an
                                    // action, quieter than the records.
                                    '[&_[data-cell-empty]]:text-xs [&_[data-cell-empty]]:text-ink-muted [&_[data-cell-empty]]:opacity-100':
                                      newRowCell(),
                                    // The rest of that line stays blank, not
                                    // a row of empty values.
                                    '[&_[data-cell-empty]]:invisible':
                                      blankRow() && !newRowCell(),
                                    'bg-accent/15 ring-1 ring-inset ring-accent/50':
                                      selection.contains(
                                        index(),
                                        columnIndex()
                                      ),
                                    '[&>:first-child:not([data-editing])]:opacity-60':
                                      saving(),
                                  }}
                                  data-grid-cell
                                  data-grid-row={index()}
                                  data-grid-column={columnIndex() + 1}
                                  data-remote-users={
                                    presence().length
                                      ? presence()
                                          .map(({ user }) => user.userId)
                                          .join(' ')
                                      : undefined
                                  }
                                >
                                  <Show
                                    when={live()}
                                    fallback={props.renderCellPreview?.(
                                      row,
                                      column,
                                      () => wraps(column().id)
                                    )}
                                  >
                                    {props.renderCell(row, column, {
                                      get emptyLabel() {
                                        return newRowCell()
                                          ? '+ New row'
                                          : undefined;
                                      },
                                      get wrap() {
                                        return wraps(column().id);
                                      },
                                      get regularWeight() {
                                        return compact();
                                      },
                                      onReady: (editor) =>
                                        register(rowId, columnId, editor),
                                      onNavigate: (direction) =>
                                        navigate(
                                          row().rowId,
                                          column().id,
                                          direction
                                        ),
                                      onNavigateRow: (direction) =>
                                        navigateRow(
                                          row().rowId,
                                          column().id,
                                          direction
                                        ),
                                    })}
                                  </Show>
                                  <Show when={presence()[0]}>
                                    {(first) => (
                                      <span
                                        aria-hidden="true"
                                        data-remote-outline
                                        class="pointer-events-none absolute inset-0"
                                        style={presenceOutline(first().user, {
                                          top: index() === first().bounds.top,
                                          bottom:
                                            index() === first().bounds.bottom,
                                          left:
                                            columnIndex() ===
                                            first().bounds.left,
                                          right:
                                            columnIndex() ===
                                            first().bounds.right,
                                        })}
                                      />
                                    )}
                                  </Show>
                                  <Show when={labelled().length}>
                                    <span class="pointer-events-none absolute right-0 bottom-full flex flex-row-reverse gap-px">
                                      <For each={labelled()}>
                                        {(user) => <PresenceTag user={user} />}
                                      </For>
                                    </span>
                                  </Show>
                                </div>
                              );
                            }}
                          </Key>
                          <Show when={hasAddColumn()}>
                            <div role="gridcell" />
                          </Show>
                        </div>
                      );
                    }}
                  </Key>
                </div>
              </div>
            </ContextMenu.Trigger>
            <ContextMenu.Portal>
              <ContextMenuContent
                class="min-w-44"
                onCloseAutoFocus={(event) => {
                  event.preventDefault();
                  const action = afterClose;
                  afterClose = undefined;
                  queueMicrotask(() => {
                    if (action) {
                      action();
                      return;
                    }
                    const target = contextTarget();
                    if (!target) return;
                    const columnId = target.columnId;
                    const cell = columnId
                      ? control(target.rowId, columnId)
                      : undefined;
                    if (cell) cell.focus();
                    else rowButtons.get(target.rowId)?.focus();
                  });
                }}
              >
                <Show
                  when={
                    props.canEdit &&
                    contextField() &&
                    canEditCell(contextField()!)
                  }
                >
                  <MenuItem
                    closeOnSelect
                    icon={PencilIcon}
                    text="Edit cell"
                    onClick={() =>
                      deferAction(() =>
                        control(
                          contextRowId(),
                          contextTarget()!.columnId!
                        )?.edit()
                      )
                    }
                  />
                </Show>
                <Show when={!props.isUnsavedRow?.(contextRowId())}>
                  <MenuItem
                    closeOnSelect
                    icon={ArrowSquareOutIcon}
                    text="Open record"
                    onClick={() =>
                      deferAction(() => props.onOpen(contextRowId()))
                    }
                  />
                  <Show
                    when={
                      props.canEdit &&
                      renameField() &&
                      contextTarget()?.columnId !== renameField()?.id
                    }
                  >
                    <MenuItem
                      closeOnSelect
                      icon={PencilIcon}
                      text="Rename"
                      onClick={() =>
                        deferAction(() =>
                          control(contextRowId(), renameField()!.id)?.edit()
                        )
                      }
                    />
                  </Show>
                  <Show when={props.canEdit && props.onDuplicate}>
                    <MenuItem
                      closeOnSelect
                      icon={CopyIcon}
                      text="Duplicate"
                      disabled={props.pending}
                      onClick={() =>
                        deferAction(() => {
                          fireAndForget(
                            props.onDuplicate?.(contextRowId()),
                            'database'
                          );
                        })
                      }
                    />
                  </Show>
                  <Show when={props.canEdit && props.onRequestDelete}>
                    <MenuSeparator />
                    <MenuItem
                      closeOnSelect
                      icon={TrashIcon}
                      text="Delete record"
                      class="text-failure data-highlighted:text-failure"
                      disabled={props.pending}
                      onClick={() =>
                        deferAction(() =>
                          props.onRequestDelete?.(contextRowId())
                        )
                      }
                    />
                  </Show>
                </Show>
              </ContextMenuContent>
            </ContextMenu.Portal>
          </ContextMenu>
          <Show when={rows().length === 0}>{props.emptyState}</Show>
          {/* A compact table ends at its last row: blank rows under it would
              read as empty records. */}
          <Show when={!compact()}>
            <div
              aria-hidden="true"
              class="grid min-h-40 flex-1"
              data-empty-grid
              style={{
                'grid-template-columns': template(),
                'background-image':
                  'repeating-linear-gradient(to bottom, transparent 0px, transparent 39px, color-mix(in srgb, var(--color-edge-muted) 60%, transparent) 39px, color-mix(in srgb, var(--color-edge-muted) 60%, transparent) 40px)',
              }}
            >
              <div class="border-r border-edge-muted/40" />
              <For each={columns()}>
                {() => <div class="border-r border-edge-muted/40" />}
              </For>
              <Show when={hasAddColumn()}>
                <div />
              </Show>
            </div>
          </Show>
          <Show when={!compact()}>
            <DatabaseTableSummary
              columns={columns()}
              rows={summaryRows()}
              hasMoreRows={props.hasMoreRows}
              template={template()}
              addColumn={hasAddColumn()}
            />
          </Show>
          <Show when={columnReorder.drop()}>
            {(drop) => (
              <InsertionLine
                drop={drop()}
                class="inset-y-0"
                data-column-drop-indicator
              />
            )}
          </Show>
        </div>
      </div>
      {props.preview?.footer}
      <DragOverlay
        class="pointer-events-none select-none bg-panel shadow-md"
        style={{ 'z-index': 1000 }}
      >
        {columnReorder.preview()}
      </DragOverlay>
    </DragDropProvider>
  );
}

/** Same color for the same viewer on every client's grid. */
function presenceColor(userId: string) {
  return `var(--color-${getHashedPaletteColor(userId)}, var(--color-pink))`;
}

type PresenceEdges = {
  top: boolean;
  right: boolean;
  bottom: boolean;
  left: boolean;
};

/** The overlay's borders: absolutely positioned, so they never size the cell. */
function presenceOutline(
  user: DatabaseCellPresence,
  edges: PresenceEdges
): JSX.CSSProperties {
  const color = presenceColor(user.peerId ?? user.userId);
  const border = `2px ${user.editing ? 'dashed' : 'solid'} ${color}`;
  return {
    'background-color': `color-mix(in srgb, ${color} 8%, transparent)`,
    'border-top': edges.top ? border : undefined,
    'border-right': edges.right ? border : undefined,
    'border-bottom': edges.bottom ? border : undefined,
    'border-left': edges.left ? border : undefined,
  };
}

/** First name when known, else the email name before its first separator. */
function presenceName(userId: string) {
  const macroId = tryMacroId(userId);
  const { firstName, lastName } = getDisplayNameParts(macroId);
  if (firstName) return firstName;
  const email = macroId ? macroIdToEmail(macroId) : userId;
  const name = email.split('@')[0]?.split(/[._+-]/)[0];
  return name
    ? name[0].toUpperCase() + name.slice(1)
    : getInitials(firstName, lastName, email);
}

/**
 * Reports whether the top edge of its positioned parent is visible between the
 * scroll container's sticky header and summary.
 */
function TopEdgeInView(props: {
  root: HTMLElement;
  header: HTMLElement | undefined;
  onChange: (inView: boolean) => void;
}) {
  let edge!: HTMLSpanElement;
  onMount(() => {
    const footer = props.root.querySelector<HTMLElement>('[data-grid-summary]');
    const observer = new IntersectionObserver(
      ([entry]) => props.onChange(entry.isIntersecting),
      {
        root: props.root,
        rootMargin: `-${props.header?.offsetHeight ?? 0}px 0px -${footer?.offsetHeight ?? 0}px 0px`,
      }
    );
    observer.observe(edge);
    onCleanup(() => observer.disconnect());
  });
  return (
    <span
      ref={edge}
      aria-hidden="true"
      class="pointer-events-none absolute inset-x-0 top-0 h-px"
    />
  );
}

function PresenceTag(props: { user: DatabaseCellPresence }) {
  const viewing = () => props.user.canEdit === false;
  const label = () =>
    `${presenceName(props.user.userId)} is ${
      props.user.editing ? 'editing' : viewing() ? 'viewing' : 'here'
    }`;
  return (
    <span
      role="note"
      aria-label={label()}
      title={label()}
      class="flex max-w-40 items-center gap-0.5 rounded-t-sm px-1.5 py-0.5 text-[11px] font-medium leading-4 text-surface shadow-sm"
      style={{
        'background-color': presenceColor(
          props.user.peerId ?? props.user.userId
        ),
      }}
    >
      <Show when={viewing()}>
        <EyeIcon aria-hidden="true" class="size-3 shrink-0" />
      </Show>
      <span class="truncate">{presenceName(props.user.userId)}</span>
    </span>
  );
}

function DraggableColumnHeader(
  props: DatabaseColumnHeaderProps & {
    canDrag: boolean;
    onDragStart: (event: MouseEvent) => void;
  }
) {
  const item = createReorderItem(props.column.id, {
    canDrag: () => props.canDrag,
    ignore: 'button, input',
    start: (event) => props.onDragStart(event),
  });
  return (
    <DatabaseColumnHeader
      {...props}
      headerRef={item.ref}
      dragHandle={props.canDrag ? { onMouseDown: item.onMouseDown } : undefined}
      dragging={item.dragging()}
    />
  );
}
