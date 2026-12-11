import { createHorizontalReorder } from '@app/components/drag-drop/create-horizontal-reorder';
import { createReorderItem } from '@app/components/drag-drop/create-reorder';
import { DragSessionSensors } from '@app/components/drag-drop/drag-session-sensors';
import { InsertionLine } from '@app/components/drag-drop/insertion-line';
import {
  type ColumnWidths,
  columnWidthLimits,
} from '@app/components/list/columns/column-layout';
import {
  type ListColumnDrag,
  ListColumnHeader,
  type ListColumnHeaderProps,
  type ListColumnResize,
  ListColumnResizeHandle,
} from '@app/components/list/ListColumnHeader';
import type { SortSelection } from '@app/features/soup';
import { getScrollParentElement } from '@core/util/scrollParent';
import { useStartDateEnabled } from '@property/hooks/useStartDateEnabled';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { DragDropProvider, DragOverlay } from '@thisbeyond/solid-dnd';
import { Tooltip } from '@ui';
import { cn } from '@ui/utils/classname';
import { createSignal, For, onMount, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { match } from 'ts-pattern';
import { searchKeepsTaskSort } from '../../constants';
import type {
  TaskBuiltinColumnId,
  TaskListColumn,
} from '../../core/task-columns';
import { useTasksView } from '../../tasks-view-context';
import type { TaskSortId } from '../../types';
import { type TaskColumnHeader, taskColumnHeader } from './task-column-cells';
import {
  taskColumnCssName,
  taskColumnMovingSide,
  taskColumnTrackWidths,
  taskListGridTemplate,
  taskTitleSlack,
} from './task-grid-template';

type SortableHeaderProps = Omit<
  ListColumnHeaderProps,
  'onClick' | 'active' | 'reversed'
> & {
  sortId?: TaskSortId;
  reverseSortId?: TaskSortId;
};

const SEARCH_SORT: SortSelection<TaskSortId> = { id: 'updated_at' };
function SortableHeader(props: SortableHeaderProps) {
  const { state, source, setPrimarySort } = useTasksView();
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
    props.sortId !== undefined && (!searching() || sortsSearch(props.sortId));
  const active = () => {
    const id = shownSort()?.id;
    return (
      id !== undefined && (id === props.sortId || id === props.reverseSortId)
    );
  };
  const reversed = () =>
    active() &&
    (shownSort()?.id === props.reverseSortId || shownSort()?.reversed === true);
  const sort = () => {
    if (!props.sortId) return;
    // Shown in place of a sort the search doesn't keep, it turns from what it shows.
    const shown = shownSort();
    if (shown?.id === props.sortId && state.sort[0]?.id !== props.sortId) {
      setPrimarySort(props.sortId, !shown.reversed);
      return;
    }
    if (props.reverseSortId && state.sort[0]?.id === props.sortId) {
      setPrimarySort(props.reverseSortId);
      return;
    }
    setPrimarySort(props.sortId);
  };
  return (
    <ListColumnHeader
      {...props}
      active={active()}
      reversed={reversed()}
      onClick={sortable() ? sort : undefined}
    />
  );
}

/** A header that is an icon at every width, with its label in a tooltip. */
function IconHeader(props: {
  label: string;
  area: string;
  header: Extract<TaskColumnHeader, { kind: 'icon' }>;
  resize?: ListColumnResize;
  drag: ListColumnDrag;
}) {
  return (
    <span
      ref={(element) => props.drag.ref(element)}
      role="columnheader"
      aria-label={props.label}
      data-column={props.area}
      class={cn(
        props.header.class,
        'flex items-center justify-end',
        props.resize ? 'relative self-stretch ps-2' : 'ms-2',
        props.drag.dragging && 'opacity-40'
      )}
      style={{ 'grid-area': props.area }}
      onMouseDown={(event) => props.drag.onMouseDown(event)}
      on:keydown={(event) => props.drag.onKeyDown(event)}
    >
      <Tooltip label={props.label} as="span" tabIndex={0}>
        <props.header.icon class="size-4" role="img" aria-label={props.label} />
      </Tooltip>
      <Show when={props.resize}>
        {(resize) => (
          <ListColumnResizeHandle label={props.label} {...resize()} />
        )}
      </Show>
    </span>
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
  const { columns: chosenColumns } = useTasksView();
  let row: HTMLDivElement | undefined;

  const widthsOnScreen = () =>
    row ? taskColumnTrackWidths(row, props.columns) : {};
  // The layout's width. An unmodified list draws its columns from CSS, which
  // can differ: `widthsOnScreen` is what a resize starts from.
  const shownWidth = (column: TaskListColumn) => {
    const shown = chosenColumns
      .shown()
      .find(({ spec }) => spec.id === column.id);
    return shown?.width ?? column.defaultWidth;
  };

  // A handle sits on the side of its column that a resize moves, so it
  // stays under the pointer. Which side that is changes only as the title's
  // width does. A handle keeps its side for the length of a drag, so it does
  // not jump to the column's other side under the pointer.
  const [movingSide, setMovingSide] = createSignal<'left' | 'right'>('left');
  let dragging = false;
  const measureMovingSide = () => {
    if (row && !dragging)
      setMovingSide(taskColumnMovingSide(row, props.columns));
  };
  const endDrag = () => {
    dragging = false;
    measureMovingSide();
  };
  onMount(() => {
    const title = row?.querySelector('[data-column="content"]');
    if (title) createResizeObserver(title, measureMovingSide);
  });

  /** One column's resize handle, wired to the column controller. */
  const columnResize = (column: TaskListColumn): ListColumnResize => {
    // Every column's width on screen when the drag or key press began. The
    // controller needs them for the first resize of an unmodified list.
    let drawn: ColumnWidths = {};
    return {
      ...columnWidthLimits(column),
      get width() {
        return shownWidth(column);
      },
      get side() {
        return movingSide();
      },
      // A left side moves only as far as the title can shrink. Past that the
      // column would grow on its right side, away from the pointer.
      maxGrow: () =>
        movingSide() === 'left' && row
          ? (taskTitleSlack(row, props.columns) ?? Number.POSITIVE_INFINITY)
          : Number.POSITIVE_INFINITY,
      startWidth: () => {
        drawn = widthsOnScreen();
        return drawn[column.id] ?? shownWidth(column);
      },
      onPreview: (width) => {
        dragging = width !== undefined;
        chosenColumns.previewWidth(column.id, width, drawn);
        if (!dragging) endDrag();
      },
      onCommit: (width) => {
        chosenColumns.setWidth(column.id, width, drawn);
        endDrag();
      },
      onReset: () =>
        chosenColumns.setWidth(
          column.id,
          column.defaultWidth,
          widthsOnScreen()
        ),
    };
  };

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
    onDrop: (id, targetId, edge) => chosenColumns.move(id, targetId, edge),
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
    chosenColumns.move(id, neighbour.id, step < 0 ? 'before' : 'after');
    if (focused instanceof HTMLElement) focused.focus();
  };

  /** One column's header as an item of the reorder. Call it inside the provider. */
  const columnDrag = (column: TaskListColumn): ListColumnDrag => {
    const item = createReorderItem(column.id, {
      canDrag: chosenColumns.enabled,
      // A press on the resize handle resizes.
      ignore: '[role="separator"]',
      start: startReorder,
    });
    return {
      ref: item.ref,
      onMouseDown: item.onMouseDown,
      onKeyDown: (event) => moveByKey(column.id, event),
      get dragging() {
        return item.dragging();
      },
    };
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
      <div
        ref={(element) => {
          row = element;
        }}
        role="row"
        class={cn(
          'task-grid-row task-grid-icon-creator grid h-10 w-full shrink-0 items-center gap-2 px-3 text-xs font-medium text-ink-extra-muted',
          startDateEnabled() && 'task-grid-dates'
        )}
        style={taskListGridTemplate(props.columns, { table: props.tableMode })}
      >
        <span
          role="columnheader"
          data-column="indicator"
          style={{ 'grid-area': 'indicator' }}
        />
        <SortableHeader
          label="Task"
          area="content"
          column="content"
          sortId="title"
        />
        <For each={props.columns}>
          {(column) => {
            const columnHandle = columnResize(column);
            // A handle only while a person can choose the columns.
            const resize = () =>
              chosenColumns.enabled() ? columnHandle : undefined;
            const drag = columnDrag(column);

            return match(taskColumnHeader(column))
              .with({ kind: 'label' }, (header) => (
                <SortableHeader
                  label={column.label}
                  area={taskColumnCssName(column.id)}
                  column={column.id}
                  sortId={header.sortId}
                  reverseSortId={header.reverseSortId}
                  class={header.class}
                  align={header.align}
                  narrowIcon={
                    header.narrowIcon && <header.narrowIcon class="size-4" />
                  }
                  onWidthChange={
                    column.kind === 'builtin'
                      ? props.onColumnWidthChange?.[column.id]
                      : undefined
                  }
                  resize={resize()}
                  drag={drag}
                />
              ))
              .with({ kind: 'icon' }, (header) => (
                <IconHeader
                  label={column.label}
                  area={column.id}
                  header={header}
                  resize={resize()}
                  drag={drag}
                />
              ))
              .exhaustive();
          }}
        </For>
      </div>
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
