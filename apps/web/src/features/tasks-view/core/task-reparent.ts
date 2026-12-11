import { subtreeEndIndex } from '@app/util/tree';
import {
  type EntityData,
  isTaskEntity,
  type TaskEntityWithProperties,
} from '@entity/types/entity';
import { isTaskDescendant, taskAncestorIds, taskParentId } from './task-tree';

/**
 * The dragged tasks whose Parent task changes when they are dropped under
 * `parentId`, or at the top level when there is none: the tasks among
 * `dragged` that are not there already, each once. A dragged task under
 * another dragged task is left out: it moves with that task and stays its
 * subtask.
 *
 * Empty when one dragged task is the new parent or one of its ancestors,
 * because the move would make a parent loop and the server rejects only a
 * direct one. The parent's ancestors are read from `tasksById`, so an
 * ancestor that is missing from it is not seen.
 */
export function tasksToReparent(
  dragged: readonly EntityData[],
  parentId: string | undefined,
  tasksById: ReadonlyMap<string, TaskEntityWithProperties>
): TaskEntityWithProperties[] {
  // A task shown in two groups can be selected twice.
  const tasks = new Map<string, TaskEntityWithProperties>();
  for (const entity of dragged) {
    if (isTaskEntity(entity) && !tasks.has(entity.id)) {
      tasks.set(entity.id, entity);
    }
  }

  if (parentId !== undefined) {
    for (const id of tasks.keys()) {
      if (id === parentId || isTaskDescendant(parentId, id, tasksById)) {
        return [];
      }
    }
  }

  const movesWithDraggedParent = (task: TaskEntityWithProperties) =>
    taskAncestorIds(task.id, tasksById).some((id) => tasks.has(id));

  return [...tasks.values()].filter(
    (task) => taskParentId(task) !== parentId && !movesWithDraggedParent(task)
  );
}

/** Where a drag in the tree layout puts the dragged tasks. */
export type TaskDropPlace = {
  /** The task they become subtasks of; none at the top level. */
  parentId: string | undefined;
  /** How deep they sit there, in the tree of the row the pointer is on. */
  depth: number;
};

/**
 * The place the pointer picks on a tree row. `chain` is the tasks the row is
 * nested under in the list, outermost first, then the row's own task.
 * `column` is the indent level under the pointer. The column after the row's
 * own makes the row the parent. The row's column, or an ancestor's, picks
 * that task's parent. Column 0 is the top level.
 *
 * A dragged task cannot go under itself. On its row, or a row under it, the
 * pick stops at the dragged task's column and names the parent it has, so a
 * drop there changes nothing.
 */
export function taskDropPlace(
  chain: readonly string[],
  column: number,
  dragged: ReadonlyMap<string, TaskEntityWithProperties>
): TaskDropPlace {
  const draggedAt = chain.findIndex((id) => dragged.has(id));
  const deepest = draggedAt === -1 ? chain.length : draggedAt;
  const depth = Math.max(0, Math.min(column, deepest));
  const draggedTask = dragged.get(chain[depth]);
  if (draggedTask) return { parentId: taskParentId(draggedTask), depth };
  return { parentId: depth === 0 ? undefined : chain[depth - 1], depth };
}

/**
 * How far past the border between two indent columns, as a share of a
 * column, the pointer goes before the pick moves to the other column.
 */
const COLUMN_HYSTERESIS = 0.25;

/**
 * The indent column under the pointer at `pointerX`, for columns that start
 * at `columnsLeft` and are `columnWidth` wide. Column 0 is the top level's.
 *
 * `previous` is the column picked last. The pick stays on it until the
 * pointer is a quarter column past its border, so a pointer that rests on a
 * border does not flip the drop between two depths.
 */
export function taskDropColumn(
  pointerX: number,
  columnsLeft: number,
  columnWidth: number,
  previous?: number
): number {
  const at = (pointerX - columnsLeft) / columnWidth;
  const keepsPrevious =
    previous !== undefined &&
    at >= previous - COLUMN_HYSTERESIS &&
    at < previous + 1 + COLUMN_HYSTERESIS;
  return keepsPrevious ? previous : Math.floor(at);
}

/** A task row of the tree layout, as a drop reads it. */
export type TaskDropRow = { taskId: string; depth: number };

/** A faded copy of a dragged task, where the pointer puts the task. */
export type TaskGhost = {
  taskId: string;
  /** The row of the list it goes before; the list's length for the end. */
  index: number;
  depth: number;
  /** The task's own row in the list; none when the list does not show it. */
  rowIndex: number | undefined;
  /**
   * The rows that show under the task and move with it, in list order: each
   * one's row in the list and the depth its copy shows at under the ghost.
   */
  subtasks: { rowIndex: number; depth: number }[];
};

/**
 * The ghosts of `taskIds` for a drop on the row at `hoveredIndex` that puts
 * them at `depth` (`taskDropPlace`). `rows` is the list as shown, with
 * undefined for a row that is not a task, such as a group header.
 *
 * The ghosts go right under the hovered row, after the rows there that are
 * deeper than `depth`, so the list still reads as a tree. That is where the
 * pointer is, not where the sort puts the tasks after the drop. They keep
 * the order of the tasks' own rows, and a task without a row goes last. The
 * rows nested under a task come with it, as deep under the ghost as they are
 * under the task.
 */
export function taskGhosts(
  rows: readonly (TaskDropRow | undefined)[],
  taskIds: readonly string[],
  hoveredIndex: number,
  depth: number
): TaskGhost[] {
  // A row that is not a task ends every subtree.
  const depths = rows.map((row) => ({ depth: row?.depth ?? -1 }));
  let index = hoveredIndex + 1;
  while (index < rows.length && depths[index].depth > depth) index++;

  const rowIndexOf = (taskId: string) => {
    const at = rows.findIndex((row) => row?.taskId === taskId);
    return at === -1 ? undefined : at;
  };
  return taskIds
    .map((taskId) => ({ taskId, rowIndex: rowIndexOf(taskId) }))
    .sort(
      (a, b) =>
        (a.rowIndex ?? Number.POSITIVE_INFINITY) -
        (b.rowIndex ?? Number.POSITIVE_INFINITY)
    )
    .map(({ taskId, rowIndex }) => {
      const subtasks =
        rowIndex === undefined
          ? []
          : depths
              .slice(rowIndex + 1, subtreeEndIndex(depths, rowIndex))
              .map((row, offset) => ({
                rowIndex: rowIndex + 1 + offset,
                depth: depth + row.depth - depths[rowIndex].depth,
              }));
      return { taskId, index, depth, rowIndex, subtasks };
    });
}

/** The part of a drop line that one row draws. */
export type TaskDropLinePart = {
  /** The depth the line sits at: the depth of the dragged task it is for. */
  depth: number;
  /** The row is the line's first, its last, or both. */
  starts: boolean;
  ends: boolean;
};

/**
 * The part of a drop line a row draws, and what the drop does: it leaves the
 * dragged task where it is, or moves it to where the line is.
 */
export type TaskDropLine = TaskDropLinePart & { kind: 'stays' | 'moves' };

/**
 * The drop line of each dragged task at `taskRowIndexes`, by row index. A
 * line runs down the task's row and every row nested under it, at the task's
 * depth, because they all move with it. `rows` is the list as shown, depth
 * first; a row that is not a task has depth 0.
 */
export function taskDropLines(
  rows: readonly { depth: number }[],
  taskRowIndexes: readonly number[]
): Map<number, TaskDropLinePart> {
  const parts = new Map<number, TaskDropLinePart>();
  for (const start of taskRowIndexes) {
    const end = subtreeEndIndex(rows, start);
    for (let index = start; index < end; index++) {
      parts.set(index, {
        depth: rows[start].depth,
        starts: index === start,
        ends: index === end - 1,
      });
    }
  }
  return parts;
}
