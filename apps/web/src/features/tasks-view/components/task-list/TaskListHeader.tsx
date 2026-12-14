import { createHorizontalReorder } from '@app/components/drag-drop/create-horizontal-reorder';
import { createReorderItem } from '@app/components/drag-drop/create-reorder';
import { DragSessionSensors } from '@app/components/drag-drop/drag-session-sensors';
import type { InsertionEdge } from '@app/components/drag-drop/horizontal-insertion';
import { InsertionLine } from '@app/components/drag-drop/insertion-line';
import {
  type ColumnSpec,
  type ColumnWidths,
  columnWidthLimits,
} from '@app/components/list/columns/column-layout';
import {
  type ListColumnDrag,
  ListColumnHeader,
  type ListColumnHeaderProps,
  type ListColumnResize,
} from '@app/components/list/ListColumnHeader';
import type { SortSelection } from '@app/features/soup';
import { createFlip } from '@app/util/flip';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getScrollParentElement } from '@core/util/scrollParent';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { Key } from '@solid-primitives/keyed';
import { DragDropProvider, DragOverlay } from '@thisbeyond/solid-dnd';
import { cn } from '@ui/utils/classname';
import { createMemo, createSignal, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { searchKeepsTaskSort, taskSortDirection } from '../../constants';
import {
  TASK_TITLE_COLUMN,
  type TaskBuiltinColumnId,
  type TaskListColumn,
} from '../../core/task-columns';
import { type TasksViewContext, useTasksView } from '../../tasks-view-context';
import type { TaskSortId } from '../../types';
import {
  TaskColumnHeaderMenu,
  type TaskColumnSort,
} from './TaskColumnHeaderMenu';
import { taskColumnHeader } from './task-column-cells';
import {
  taskColumnCssName,
  taskColumnFlipKey,
  taskColumnTrackWidths,
  taskListGridTemplate,
} from './task-grid-template';

const SEARCH_SORT: SortSelection<TaskSortId> = { id: 'updated_at' };

type HeaderSortIds = {
  /** The sort a click sets; a second click sets `reverseSortId`. */
  sortId?: TaskSortId;
  reverseSortId?: TaskSortId;
};

/** How a header sorts the list: a click on it, or a direction from its menu. */
function taskHeaderSort(view: TasksViewContext, ids: HeaderSortIds) {
  const { state, source, setPrimarySort } = view;
  const searching = () => Boolean(state.search.trim());
  // A search keeps the service's order, or reruns the list's query, which
  // keeps every sort but a date sort.
  const sortsSearch = (id: TaskSortId) =>
    source.sortsSearchResults && searchKeepsTaskSort(id);
  const shownSort = () => {
    const selected = state.sort[0];
    if (!searching()) return selected;
    return selected && sortsSearch(selected.id) ? selected : SEARCH_SORT;
  };
  const sortable = () =>
    ids.sortId !== undefined && (!searching() || sortsSearch(ids.sortId));
  const active = () => {
    const id = shownSort()?.id;
    return id !== undefined && (id === ids.sortId || id === ids.reverseSortId);
  };
  const reversed = () =>
    active() &&
    (shownSort()?.id === ids.reverseSortId || shownSort()?.reversed === true);
  const toggle = () => {
    if (!ids.sortId) return;
    // Shown in place of a sort the search doesn't keep, it turns from what it shows.
    const shown = shownSort();
    if (shown?.id === ids.sortId && state.sort[0]?.id !== ids.sortId) {
      setPrimarySort(ids.sortId, !shown.reversed);
      return;
    }
    if (ids.reverseSortId && state.sort[0]?.id === ids.sortId) {
      setPrimarySort(ids.reverseSortId);
      return;
    }
    setPrimarySort(ids.sortId);
  };
  const menuSort = (sortId: TaskSortId): TaskColumnSort => {
    const natural = taskSortDirection(sortId);
    return {
      direction: () => {
        if (!active()) return undefined;
        if (!reversed()) return natural;
        return natural === 'asc' ? 'desc' : 'asc';
      },
      setDirection: (direction) => {
        if (direction === natural) setPrimarySort(sortId, false);
        else if (ids.reverseSortId) setPrimarySort(ids.reverseSortId, false);
        else setPrimarySort(sortId, true);
      },
    };
  };
  return {
    active,
    reversed,
    toggle: () => (sortable() ? toggle : undefined),
    /** The header menu's sort, while the header can sort. */
    menu: () => (ids.sortId && sortable() ? menuSort(ids.sortId) : undefined),
  };
}

type SortableHeaderProps = Omit<
  ListColumnHeaderProps,
  'onClick' | 'active' | 'reversed'
> &
  HeaderSortIds;

function SortableHeader(props: SortableHeaderProps) {
  const sort = taskHeaderSort(useTasksView(), props);
  return (
    <ListColumnHeader
      {...props}
      active={sort.active()}
      reversed={sort.reversed()}
      onClick={sort.toggle()}
    />
  );
}

/** Alt+Left is one place to the left and Alt+Right one to the right. Any other key is 0. */
function altArrowStep(event: KeyboardEvent): -1 | 0 | 1 {
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
    return 0;
  if (event.key === 'ArrowLeft') return -1;
  if (event.key === 'ArrowRight') return 1;
  return 0;
}

export function TaskListHeader(props: {
  columns: readonly TaskListColumn[];
  /** A person chose the columns: each takes its width from the list root. */
  tableMode: boolean;
  /** Called with a header's width, for the columns it names. An icon header reports none. */
  onColumnWidthChange?: Partial<
    Record<TaskBuiltinColumnId, (width: number) => void>
  >;
}) {
  const startDateEnabled = useStartDateEnabled();
  const view = useTasksView();
  const chosenColumns = view.columns;
  let row: HTMLDivElement | undefined;

  // The header menu opens from a button where the list has a menu at all.
  const menuButton = () => chosenColumns.enabled() && !isTouchDevice();

  const widthsOnScreen = () =>
    row ? taskColumnTrackWidths(row, props.columns) : {};
  // The layout's width. An unmodified list draws its columns from CSS, and a
  // title without a width fills the room, which can differ: `widthsOnScreen`
  // is what a resize starts from.
  const shownWidth = (column: ColumnSpec) => {
    if (column.id === TASK_TITLE_COLUMN.id)
      return chosenColumns.titleWidth() ?? column.defaultWidth;
    const shown = chosenColumns
      .shown()
      .find(({ spec }) => spec.id === column.id);
    return shown?.width ?? column.defaultWidth;
  };

  /**
   * One column's resize handle, or the title's, wired to the column
   * controller. A double-click calls `onReset`.
   */
  const columnResize = (
    column: ColumnSpec,
    onReset: () => void
  ): ListColumnResize => {
    // Every column's width on screen when the drag or key press began. The
    // controller needs them for the first resize of an unmodified list.
    let drawn: ColumnWidths = {};
    return {
      ...columnWidthLimits(column),
      get width() {
        return shownWidth(column);
      },
      startWidth: () => {
        drawn = widthsOnScreen();
        return drawn[column.id] ?? shownWidth(column);
      },
      onPreview: (width) => chosenColumns.previewWidth(column.id, width, drawn),
      onCommit: (width) => chosenColumns.setWidth(column.id, width, drawn),
      onReset,
    };
  };
  // A double-click gives a column its default width, and the title back the
  // room the columns leave.
  const resetToDefault = (column: TaskListColumn) => () =>
    chosenColumns.setWidth(column.id, column.defaultWidth, widthsOnScreen());
  const titleHandle = columnResize(
    TASK_TITLE_COLUMN,
    chosenColumns.resetTitleWidth
  );

  // Found when a drag starts: the list, and its own scroller when the header
  // is inside it. A list that only clips its columns has no scroller, and
  // then nothing scrolls sideways during the drag.
  const [list, setList] = createSignal<HTMLElement>();
  let scroller: HTMLElement | undefined;
  const findScroller = () => {
    const root = row?.closest<HTMLElement>('[role="grid"]') ?? undefined;
    const scrollParent = getScrollParentElement(row ?? null);
    setList(root);
    scroller =
      scrollParent && root?.contains(scrollParent) ? scrollParent : undefined;
  };

  // A moved column and the columns it passes glide to their new places, in
  // the header and in every row. The list is found before the move: the
  // first stored layout puts a new header in its place.
  let flipRoot: HTMLElement | undefined;
  const flip = createFlip(() => flipRoot);
  const moveColumn = (id: string, targetId: string, edge: InsertionEdge) => {
    flipRoot = row?.closest<HTMLElement>('[role="grid"]') ?? undefined;
    flip.record();
    chosenColumns.move(id, targetId, edge);
    flip.play();
  };

  // A person drags a column's header to move the column. The checkbox and
  // the title are no items of the reorder, so neither moves.
  const reorder = createHorizontalReorder({
    order: () => props.columns.map((column) => column.id),
    getViewport: () => scroller ?? list(),
    enabled: chosenColumns.enabled,
    // No drop over the title: a column never lands before it, and a column
    // scrolled under a pinned title is out of reach.
    bounds: (element) => {
      const box = element.getBoundingClientRect();
      const title = row
        ?.querySelector('[data-column="content"]')
        ?.getBoundingClientRect();
      return {
        left: Math.max(box.left, title?.right ?? box.left),
        right: box.right,
        top: box.top,
        bottom: box.bottom,
      };
    },
    boundaryInViewport: true,
    previewMarker: 'data-task-column-drag-preview',
    indicatorLeft: (boundary) =>
      boundary - (list()?.getBoundingClientRect().left ?? 0),
    onDrop: moveColumn,
  });
  const startReorder = (event: MouseEvent) => {
    findScroller();
    reorder.start(event);
  };
  // A header that can be dragged has a resize handle, so its box starts
  // where its column does, with the 8px gap from the column before it as
  // padding. The line goes in the middle of that gap.
  const landing = () => {
    const drop = reorder.drop();
    return drop && { ...drop, left: drop.left + 4 };
  };

  // Alt+Left and Alt+Right move a column one place, from any focus in its
  // header: the sort button, the icon or the resize handle.
  const moveByKey = (id: string, event: KeyboardEvent) => {
    const step = altArrowStep(event);
    if (step === 0 || !chosenColumns.enabled()) return;

    // Without this the browser goes back or forward a page.
    event.preventDefault();
    event.stopPropagation();

    const index = props.columns.findIndex((column) => column.id === id);
    const neighbour = props.columns[index + step];
    if (!neighbour) return;

    // The header cells change places in the DOM, which can drop the focus.
    const focused = document.activeElement;
    moveColumn(id, neighbour.id, step < 0 ? 'before' : 'after');
    if (focused instanceof HTMLElement) focused.focus();
  };

  /** One column's header as an item of the reorder. Call it inside the provider. */
  const columnDrag = (columnId: string): ListColumnDrag => {
    const item = createReorderItem(columnId, {
      canDrag: chosenColumns.enabled,
      // A press on the resize handle resizes.
      ignore: '[role="separator"]',
      start: startReorder,
    });
    return {
      ref: (element) => {
        item.ref(element);
        element.dataset.flipKey = taskColumnFlipKey(undefined, columnId);
      },
      onMouseDown: item.onMouseDown,
      onKeyDown: (event) => moveByKey(columnId, event),
      get dragging() {
        return item.dragging();
      },
    };
  };

  // The header menu sorts by a column as a click on its header does.
  const sortOf = (cell: string) => {
    if (cell === 'content')
      return taskHeaderSort(view, { sortId: 'title' }).menu();
    const column = props.columns.find(({ id }) => id === cell);
    const header =
      column && taskColumnHeader(column, chosenColumns.personVariant);
    return header && taskHeaderSort(view, header).menu();
  };

  return (
    <DragDropProvider
      collisionDetector={reorder.collisionDetector}
      onDragStart={reorder.onDragStart}
      onDragEnd={reorder.onDragEnd}
    >
      {/* A drag starts 4px from the press, so a click still sorts. */}
      <DragSessionSensors
        getViewport={() => scroller}
        axis="x"
        activationDistance={4}
        onCancel={reorder.cancel}
      />
      {/* Touch has the Display sheet: a long press opens no menu. A move
          from the menu glides as a dragged one does. */}
      <TaskColumnHeaderMenu
        columns={{ ...chosenColumns, move: moveColumn }}
        shown={props.columns}
        sortOf={sortOf}
        disabled={!chosenColumns.enabled() || isTouchDevice()}
      >
        <div
          ref={(element) => {
            row = element;
          }}
          role="row"
          class={cn(
            'task-grid-row task-grid-icon-creator grid h-10 w-full shrink-0 items-center gap-2 px-3 text-xs font-medium text-ink-extra-muted',
            startDateEnabled() && 'task-grid-dates'
          )}
          style={taskListGridTemplate(props.columns, {
            table: props.tableMode,
          })}
        >
          <span
            role="columnheader"
            data-column="indicator"
            style={{ 'grid-area': 'indicator' }}
          />
          <SortableHeader
            label={TASK_TITLE_COLUMN.label}
            area="content"
            column={TASK_TITLE_COLUMN.id}
            sortId="title"
            resize={chosenColumns.enabled() ? titleHandle : undefined}
            menu={menuButton()}
          />
          {/* Keyed by id: a moved column keeps its header, so it can glide. */}
          <Key each={props.columns} by={(column) => column.id}>
            {(column) => {
              // Rebuilt when the column's limits change; its id never does.
              const columnHandle = createMemo(() =>
                columnResize(column(), resetToDefault(column()))
              );
              // A handle only while a person can choose the columns.
              const resize = () =>
                chosenColumns.enabled() ? columnHandle() : undefined;
              const drag = columnDrag(column().id);
              const onWidthChange = () => {
                const spec = column();
                return spec.kind === 'builtin'
                  ? props.onColumnWidthChange?.[spec.id]
                  : undefined;
              };

              // A column of people switches its header in place as its width
              // crosses the breakpoint, so a resize drag keeps its handle.
              const header = createMemo(() =>
                taskColumnHeader(column(), chosenColumns.personVariant)
              );
              const narrowIcon = () => {
                const Icon = header().narrowIcon;
                return Icon && <Icon class="size-4" />;
              };

              return (
                <SortableHeader
                  label={column().label}
                  area={taskColumnCssName(column().id)}
                  column={column().id}
                  sortId={header().sortId}
                  reverseSortId={header().reverseSortId}
                  class={header().class}
                  align={header().align}
                  narrowIcon={narrowIcon()}
                  iconOnly={header().iconOnly}
                  onWidthChange={onWidthChange()}
                  resize={resize()}
                  menu={menuButton() && !header().iconOnly}
                  drag={drag}
                />
              );
            }}
          </Key>
        </div>
      </TaskColumnHeaderMenu>
      {/* The line runs down the list: the preview covers the header row. */}
      <Show when={landing()}>
        {(drop) => (
          <Portal mount={list()}>
            <InsertionLine drop={drop()} class="inset-y-0" />
          </Portal>
        )}
      </Show>
      <DragOverlay
        class="pointer-events-none select-none bg-panel text-xs font-medium text-ink-extra-muted shadow-md"
        style={{ 'z-index': 1000 }}
      >
        {reorder.preview()}
      </DragOverlay>
    </DragDropProvider>
  );
}
