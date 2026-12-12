import {
  FAST_POINTER_START,
  fastPointerHold,
} from '@app/components/drag-drop/fast-pointer-hold';
import { removeValue } from '@app/lib/signals/store-array-updaters';
import { createFlip } from '@app/util/flip';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  draggedSelectionClearer,
  isEntityDragData,
  isTaskEntity,
  type TaskEntityWithProperties,
} from '@entity';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { createDroppable, useDragDropContext } from '@thisbeyond/solid-dnd';
import {
  type Accessor,
  batch,
  createComputed,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  on,
  onCleanup,
  type ParentProps,
  untrack,
  useContext,
} from 'solid-js';
import {
  type TaskDropLine,
  taskDropColumn,
  taskDropLines,
  taskDropPlace,
  taskGhosts,
  tasksToReparent,
} from '../../core/task-reparent';
import { taskParentId } from '../../core/task-tree';
import { createTaskReparent } from '../../primitives/create-task-reparent';
import type { TasksDataSourceItem } from '../../queries/use-tasks-query';
import { useTasksView } from '../../tasks-view-context';
import { taskContentFlipKey } from './task-grid-template';

type TaskRow = Extract<TasksDataSourceItem, { kind: 'entity' }>;

/**
 * The task row a drag is over, where its indent columns are on screen, and
 * its height.
 */
type HoveredRow = {
  rowId: string;
  columnsLeft: number;
  columnWidth: number;
  rowHeight: number;
};

type TaskParentDrop = {
  /**
   * Makes the list one drop target, so a drag over a ghost, a group header
   * or the space under the rows is still a drag in the tree.
   */
  listRef: (element: HTMLElement) => void;
  /** Makes a task row of the list a place to drop tasks. Returns the row's ref. */
  target: (
    rowId: Accessor<string | undefined>
  ) => (element: HTMLElement) => void;
  /** The list's rows, with the ghost rows a drop where the pointer is shows. */
  rows: Accessor<TasksDataSourceItem[]>;
  /** A ghost row's place; undefined for a row that is not a ghost. */
  ghost: (rowId: string) => GhostRow | undefined;
  /**
   * The part of a drop line the row draws while a task is dragged: on a
   * ghost and the rows under it, or on a dragged task that a drop leaves in
   * place and the rows under it.
   */
  dropLine: (rowId: string) => TaskDropLine | undefined;
};

/**
 * A faded copy of a row that a drop moves: a dragged task, or a row nested
 * under one. It shows where the row lands.
 */
type GhostRow = {
  id: string;
  entity: TaskRow['entity'];
  depth: number;
  /** The row it copies; none for a task the list does not show. */
  ofRowId: string | undefined;
};

/** The ghost rows that go into the list before the row at `index`. */
type Ghost = { index: number; rows: GhostRow[] };

const sameGhosts = (a: readonly Ghost[], b: readonly Ghost[]) =>
  a.length === b.length &&
  a.every((ghost, at) => {
    const other = b[at];
    return (
      ghost.index === other.index &&
      ghost.rows.length === other.rows.length &&
      ghost.rows.every((row, rowAt) => {
        const otherRow = other.rows[rowAt];
        return (
          row.id === otherRow.id &&
          row.entity === otherRow.entity &&
          row.depth === otherRow.depth &&
          row.ofRowId === otherRow.ofRowId
        );
      })
    );
  });

/** Short, so the ghost keeps up with the pointer. */
const ROW_GLIDE_MS = 80;

const ghostRow = (
  entity: TaskRow['entity'],
  depth: number,
  ofRowId: string | undefined
): GhostRow => ({ id: `task-drop-ghost:${entity.id}`, entity, depth, ofRowId });

/**
 * Drop handling for one task list in the tree layout. The row under the
 * pointer and the indent column under the pointer pick the dragged tasks'
 * new parent (`taskDropPlace`), under the rules of `tasksToReparent`. While
 * the pointer is elsewhere in the list, such as on a ghost or a group header,
 * the last task row keeps its role and the column still follows the pointer.
 * The rows share one loaded task index and one save, so a row costs only its
 * droppable. Returns undefined outside the app's DragDropProvider, where
 * there is nothing to drag.
 */
function createTaskParentDrop(): TaskParentDrop | undefined {
  const context = useDragDropContext();
  if (!context) return undefined;
  const [dnd, { onDragOver, onDragEnd }] = context;

  const { source, setState } = useTasksView();
  const { reparent } = createTaskReparent();

  // Every loaded task, so the rule sees an ancestor that is in a collapsed
  // group or under a collapsed task. `items` holds only the rows on show;
  // `boardRows` holds every row but is empty while the list shows the rows
  // of the previous filter.
  const loadedTasks = createMemo(() => {
    const tasks = new Map<string, TaskEntityWithProperties>();
    for (const row of [...(source.boardRows?.() ?? []), ...source.items()]) {
      if (row.kind === 'entity') tasks.set(row.entity.id, row.entity);
    }
    return tasks;
  });

  /** The tasks a drag moves. An Alt drag is a copy, and a task has one parent. */
  const draggedTasks = (data: unknown) => {
    if (!isEntityDragData(data) || data.operation() !== 'move') return [];
    return (data.selection?.entities() ?? [data]).filter(isTaskEntity);
  };
  // A drag that moves no task passes through to whatever is behind the list.
  const isDropTargetDisabled = () =>
    draggedTasks(dnd.active.draggable?.data).length === 0;

  const listId = `task-parent-drop:${createUniqueId()}`;
  const list = createDroppable(listId, { isDropTargetDisabled });
  let listElement: HTMLElement | undefined;
  /** The number of drops that are being saved. */
  const [saving, setSaving] = createSignal(0);
  /** The last drop, while it is being saved. */
  const [landing, setLanding] = createSignal<Drop>();
  const rowIds = new Map<string | number, Accessor<string | undefined>>();
  const [hovered, setHovered] = createSignal<HoveredRow>();

  onDragOver(({ droppable }) => {
    if (droppable?.id === listId) return;
    const rowId = droppable ? rowIds.get(droppable.id)?.() : undefined;
    if (!droppable || rowId === undefined) {
      setHovered(undefined);
      return;
    }
    // Every tree row starts with an element as wide as one indent step.
    const column = droppable.node
      .querySelector('[data-task-tree-column]')
      ?.getBoundingClientRect();
    setHovered({
      rowId,
      columnsLeft: column?.left ?? 0,
      columnWidth: column?.width ?? 0,
      rowHeight: droppable.layout.height,
    });
  });

  // How fast the pointer crosses rows. A computation, not an effect, so the
  // hold sees a move before the drop the move makes.
  const pointer = createSolidMachine({
    initial: FAST_POINTER_START,
    def: fastPointerHold,
    scopes: {
      holding: (state, dispatch) => {
        const timer = setTimeout(
          () => dispatch({ t: 'hold-ended' }),
          state.until - performance.now()
        );
        return () => clearTimeout(timer);
      },
    },
  });
  createComputed(() => {
    const pointerY = dnd.active.sensor?.coordinates.current.y;
    const rowHeight = untrack(hovered)?.rowHeight;
    if (pointerY === undefined || !rowHeight) return;
    pointer.dispatch({
      t: 'moved',
      sample: { at: performance.now(), y: pointerY },
      rowHeight,
    });
  });
  const isHolding = createMemo(() => pointer.state().t === 'holding');

  /**
   * The indent column under the pointer: 0 is the top level's. `previous`
   * is the column picked before, which the pick keeps near its border.
   */
  const columnAt = (over: HoveredRow | undefined, previous?: number) => {
    const pointerX = dnd.active.sensor?.coordinates.current.x;
    // Without a measured column the pick is the row itself, as the parent.
    if (!over || pointerX === undefined || over.columnWidth <= 0) {
      return Number.POSITIVE_INFINITY;
    }
    return taskDropColumn(
      pointerX,
      over.columnsLeft,
      over.columnWidth,
      previous !== undefined && Number.isFinite(previous) ? previous : undefined
    );
  };

  /** What a drop of `data` does while the pointer is over `over`, in `column`. */
  const dropAt = (
    data: unknown,
    over: HoveredRow | undefined,
    column: number
  ) => {
    const dragged = new Map(draggedTasks(data).map((task) => [task.id, task]));
    const index = source.items().findIndex((row) => row.id === over?.rowId);
    const row = source.items()[index];
    if (row?.kind !== 'entity' || dragged.size === 0) return undefined;
    const ancestorIds = source.treeMeta?.(row.id)?.ancestorIds ?? [];
    const place = taskDropPlace(
      [...ancestorIds, row.entity.id],
      column,
      dragged
    );
    const moved = tasksToReparent(
      [...dragged.values()],
      place.parentId,
      loadedTasks()
    );
    return {
      parentId: place.parentId,
      depth: place.depth,
      moved,
      dragged,
      hoveredIndex: index,
    };
  };
  type Drop = NonNullable<ReturnType<typeof dropAt>>;
  /** Two drops of the same tasks that put them in the same place. */
  const sameDrop = (a: Drop, b: Drop) =>
    a.parentId === b.parentId &&
    a.depth === b.depth &&
    a.hoveredIndex === b.hoveredIndex &&
    a.moved.length === b.moved.length &&
    a.moved.every((task, at) => task === b.moved[at]) &&
    a.dragged.size === b.dragged.size &&
    [...a.dragged].every(([id, task]) => b.dragged.get(id) === task);

  // Its own memo: the pending drop changes only when the pointer crosses
  // into another column, not on every move.
  const column = createMemo((previous: number | undefined) =>
    columnAt(hovered(), previous)
  );
  const pendingDrop = createMemo<Drop | undefined>(
    (shown) => {
      // Released: the drop shows as it was until `onDragEnd` has handled it.
      if (!dnd.active.draggable && hovered()) return shown;
      return dropAt(dnd.active.draggable?.data, hovered(), column());
    },
    undefined,
    { equals: (a, b) => a === b || (!!a && !!b && sameDrop(a, b)) }
  );
  /**
   * The pending drop, at once, but held while the pointer races across rows
   * (`fastPointerHold`), so the ghosts and the rows stay where they are. The
   * first drop of a drag and the end of a drag show at once. A release does
   * not wait: `onDragEnd` drops where the pointer is.
   */
  const followedDrop = createMemo<Drop | undefined>(
    (shown) => {
      const drop = pendingDrop();
      return shown && drop && isHolding() ? shown : drop;
    },
    undefined,
    { equals: (a, b) => a === b || (!!a && !!b && sameDrop(a, b)) }
  );
  /**
   * The drop the list shows: the followed one, or the one that was just
   * made, until the list shows its tasks under their new parent. So a ghost
   * stays until its task takes its place.
   */
  const shownDrop = createMemo(() => {
    const followed = followedDrop();
    if (followed) return followed;
    const drop = landing();
    const hasLanded = drop?.moved.every((task) => {
      const shown = loadedTasks().get(task.id);
      return !shown || taskParentId(shown) === drop.parentId;
    });
    return hasLanded ? undefined : drop;
  });

  onDragEnd(({ draggable }) => {
    pointer.dispatch({ t: 'reset' });
    // The drag is over, so the drop is worked out again from where it ended.
    const over = hovered();
    const data = draggable.data;
    const dropped = dropAt(data, over, columnAt(over, column()));
    if (!dropped || dropped.moved.length === 0 || !isEntityDragData(data)) {
      setHovered(undefined);
      return;
    }
    // The rows move under their new parent before the server answers, so
    // its subtasks show at once. The selection waits for the answer.
    const { parentId, moved } = dropped;
    batch(() => {
      setHovered(undefined);
      setLanding(dropped);
      setSaving((count) => count + 1);
      if (parentId !== undefined) {
        setState('collapsedTaskIds', removeValue(parentId));
      }
    });
    const clearSelection = draggedSelectionClearer(data);
    const save = async () => {
      const saved = await reparent(moved, parentId);
      batch(() => {
        setSaving((count) => count - 1);
        setLanding((drop) => (drop === dropped ? undefined : drop));
      });
      if (saved) clearSelection();
    };
    fireAndForget(save(), 'task-parent-drop');
  });

  /**
   * The copies a drop shows, right under the row the pointer is on: each task
   * it moves, then the rows under it. The same value while the pointer moves
   * without changing them.
   */
  const ghosts = createMemo(
    (): Ghost[] => {
      const dropped = shownDrop();
      if (!dropped || dropped.moved.length === 0) return [];
      const items = source.items();
      const rows = items.map((row) => {
        const meta = row.kind === 'entity' && source.treeMeta?.(row.id);
        return meta ? { taskId: row.entity.id, depth: meta.depth } : undefined;
      });
      const tasks = new Map(dropped.moved.map((task) => [task.id, task]));
      return taskGhosts(
        rows,
        [...tasks.keys()],
        dropped.hoveredIndex,
        dropped.depth
      ).map((ghost) => {
        const ownRow =
          ghost.rowIndex === undefined ? undefined : items[ghost.rowIndex];
        const task = tasks.get(ghost.taskId);
        return {
          index: ghost.index,
          rows: [
            // A task the list does not show has no row to copy, only itself.
            ...(task ? [ghostRow(task, ghost.depth, ownRow?.id)] : []),
            ...ghost.subtasks.flatMap(({ rowIndex, depth }) => {
              const row = items[rowIndex];
              return row.kind === 'entity'
                ? [ghostRow(row.entity, depth, row.id)]
                : [];
            }),
          ],
        };
      });
    },
    undefined,
    { equals: sameGhosts }
  );
  const ghostRows = createMemo(
    () =>
      new Map(
        ghosts().flatMap((ghost) => ghost.rows.map((row) => [row.id, row]))
      )
  );

  // Each change of the ghosts makes new ghost rows, so the list adds and
  // removes their elements and never reorders the others. Moving the dragged
  // row's element in the DOM would take its pointer capture and end the drag.
  const rows = createMemo(() => {
    const withGhosts = [...source.items()];
    // From the last ghost, so each index still counts the list's own rows.
    for (const ghost of ghosts().toReversed()) {
      const copies = ghost.rows.map(
        ({ id, entity }): TasksDataSourceItem => ({
          kind: 'entity',
          id,
          entity,
        })
      );
      withGhosts.splice(ghost.index, 0, ...copies);
    }
    return withGhosts;
  });

  // The rows glide to their new place when a ghost moves and when a drop
  // lands. Their old places are read before the list changes: a computation
  // runs before the effects that update the DOM.
  const flip = createFlip(() => listElement, ROW_GLIDE_MS);
  // When a drop lands, its ghosts go and the rows they copy take their
  // place: each of those rows starts where its ghost was.
  let startsAsGhost = new Map<string, string>();
  createComputed(
    on(
      ghosts,
      (shown, shownBefore) => {
        flip.record();
        if (shown.length > 0 || dnd.active.draggable || !landing()) return;
        startsAsGhost = new Map(
          (shownBefore ?? [])
            .flatMap((ghost) => ghost.rows)
            .flatMap(({ id, ofRowId }) =>
              ofRowId === undefined
                ? []
                : [
                    [ofRowId, id],
                    [taskContentFlipKey(ofRowId), taskContentFlipKey(id)],
                  ]
            )
        );
      },
      { defer: true }
    )
  );
  createComputed(
    on(
      source.items,
      () => {
        if (saving() > 0) flip.record();
      },
      { defer: true }
    )
  );
  createEffect(
    on(
      rows,
      () => {
        flip.play(startsAsGhost);
        startsAsGhost = new Map();
      },
      { defer: true }
    )
  );

  /** A dragged task's row that no other dragged task's row is nested over. */
  const isDraggedRoot = (
    row: TasksDataSourceItem,
    dragged: ReadonlyMap<string, unknown>
  ) =>
    row.kind === 'entity' &&
    dragged.has(row.entity.id) &&
    !source.treeMeta?.(row.id)?.ancestorIds.some((id) => dragged.has(id));

  const dropLines = createMemo(() => {
    const lines = new Map<string, TaskDropLine>();
    const dropped = shownDrop();
    if (!dropped) return lines;
    const shown = rows();
    const depths = shown.map((row) => ({
      depth:
        ghostRows().get(row.id)?.depth ?? source.treeMeta?.(row.id)?.depth ?? 0,
    }));
    // The tasks a drop moves have their line on their ghosts. When it moves
    // none, the dragged tasks have it on their own rows.
    const moves = dropped.moved.length > 0;
    const ghostIds = new Set(ghosts().map((ghost) => ghost.rows[0]?.id));
    const lineStarts = shown.flatMap((row, index) => {
      const starts = moves
        ? ghostIds.has(row.id)
        : isDraggedRoot(row, dropped.dragged);
      return starts ? [index] : [];
    });
    for (const [index, part] of taskDropLines(depths, lineStarts)) {
      lines.set(shown[index].id, { kind: moves ? 'moves' : 'stays', ...part });
    }
    return lines;
  });

  return {
    listRef: (element) => {
      listElement = element;
      list.ref(element);
    },
    target: (rowId) => {
      const droppableId = `${listId}:${createUniqueId()}`;
      const droppable = createDroppable(droppableId, { isDropTargetDisabled });
      rowIds.set(droppableId, rowId);
      onCleanup(() => rowIds.delete(droppableId));
      return droppable.ref;
    },
    rows,
    ghost: (rowId) => ghostRows().get(rowId),
    dropLine: (rowId) => dropLines().get(rowId),
  };
}

const TaskParentDropContext = createContext<TaskParentDrop>();

/**
 * Lets the task rows inside it take dropped tasks: as subtasks of a task, or
 * as top-level tasks. The list inside it draws `useTaskParentDrop().rows`.
 */
export function TaskParentDropProvider(props: ParentProps) {
  const parentDrop = createTaskParentDrop();
  return (
    <TaskParentDropContext.Provider value={parentDrop}>
      <div class="contents" ref={parentDrop?.listRef}>
        {props.children}
      </div>
    </TaskParentDropContext.Provider>
  );
}

/**
 * The tree layout's drop handling for the list and its rows. Undefined
 * outside a `TaskParentDropProvider`: the list then takes no such drop.
 */
export function useTaskParentDrop(): TaskParentDrop | undefined {
  return useContext(TaskParentDropContext);
}
