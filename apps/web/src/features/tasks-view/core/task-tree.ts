import { ancestorIds, type TreeRow, treeRows } from '@app/util/tree';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import { getTaskReferencedEntityIds } from '@entity/utils/task-entity-references';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyApiValues } from '@property/types';

/**
 * One row of the tree layout: a task and where it sits under its parents.
 * `detachedParentId` means the task has a Parent task that is not in the
 * input list.
 */
export type TaskTreeEntry<T> = Omit<TreeRow, 'id'> & { task: T };

/** The task's Parent task. Subtasks is the server's mirror and is never read. */
export function taskParentId(
  task: TaskEntityWithProperties
): string | undefined {
  return getTaskReferencedEntityIds(task, SYSTEM_PROPERTY_IDS.PARENT_TASK)[0];
}

/**
 * The value a save sends to make `parentId` a task's Parent task, or to
 * clear the Parent task when there is none.
 */
export function parentTaskValue(
  parentId: string | undefined
): PropertyApiValues {
  return {
    valueType: 'ENTITY',
    refs:
      parentId === undefined
        ? null
        : [{ entity_id: parentId, entity_type: 'TASK' }],
  };
}

/**
 * `tasks` as tree rows, depth first. A task nests under its parent only when
 * the parent is in `tasks`; top-level rows and siblings keep the input order.
 * A task in a parent loop is a top-level row, so every task appears once. The
 * server rejects only a direct cycle, so a longer loop can be stored.
 */
export function buildTaskTree<T extends TaskEntityWithProperties>(
  tasks: readonly T[]
): TaskTreeEntry<T>[] {
  const tasksById = new Map<string, T>();
  for (const task of tasks) {
    if (!tasksById.has(task.id)) tasksById.set(task.id, task);
  }
  // Every id the tree reads or returns is a key of `tasksById`.
  const taskOf = (id: string) => tasksById.get(id)!;
  return treeRows(tasksById.keys(), (id) => taskParentId(taskOf(id))).map(
    ({ id, ...place }) => ({ task: taskOf(id), ...place })
  );
}

/**
 * The tasks on `taskId`'s parent chain, nearest first. The chain is read from
 * `tasksById` only and ends at a task that is missing from it. In a parent
 * loop it ends before it comes back to `taskId`.
 */
export function taskAncestorIds(
  taskId: string,
  tasksById: ReadonlyMap<string, TaskEntityWithProperties>
): string[] {
  return ancestorIds(taskId, (id) => {
    const task = tasksById.get(id);
    return task && taskParentId(task);
  });
}

/**
 * Whether `ancestorId` is on `taskId`'s parent chain, as `taskAncestorIds`
 * reads it. A task is never its own descendant, even in a parent loop.
 */
export function isTaskDescendant(
  taskId: string,
  ancestorId: string,
  tasksById: ReadonlyMap<string, TaskEntityWithProperties>
): boolean {
  return taskAncestorIds(taskId, tasksById).includes(ancestorId);
}
