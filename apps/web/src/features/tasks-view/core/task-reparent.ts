import {
  type EntityData,
  isTaskEntity,
  type TaskEntityWithProperties,
} from '@entity/types/entity';
import { isTaskDescendant, taskParentId } from './task-tree';

/**
 * The dragged tasks that become subtasks of `targetId` when dropped on it:
 * the tasks among `dragged` that are not under the target already, each once.
 *
 * Empty when one dragged task is the target or one of its ancestors, because
 * the move would make a parent loop and the server rejects only a direct one.
 * The target's ancestors are read from `tasksById`, so an ancestor that is
 * missing from it is not seen.
 */
export function tasksToReparent(
  dragged: readonly EntityData[],
  targetId: string,
  tasksById: ReadonlyMap<string, TaskEntityWithProperties>
): TaskEntityWithProperties[] {
  // A task shown in two groups can be selected twice.
  const tasks = new Map<string, TaskEntityWithProperties>();
  for (const entity of dragged) {
    if (isTaskEntity(entity) && !tasks.has(entity.id)) {
      tasks.set(entity.id, entity);
    }
  }

  for (const id of tasks.keys()) {
    if (id === targetId || isTaskDescendant(targetId, id, tasksById)) return [];
  }

  return [...tasks.values()].filter((task) => taskParentId(task) !== targetId);
}
