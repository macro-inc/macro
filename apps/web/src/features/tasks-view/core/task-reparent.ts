import {
  type EntityData,
  isTaskEntity,
  type TaskEntityWithProperties,
} from '@entity/types/entity';
import { isTaskDescendant, taskParentId } from './task-tree';

/**
 * The dragged tasks that become subtasks of `targetId` when dropped on it:
 * the tasks among `dragged` that are not under the target already.
 *
 * Empty when one dragged task is the target or one of its ancestors, because
 * the move would make a parent loop and the server rejects only a direct one.
 * The target's ancestors are read from `tasksById`.
 */
export function tasksToReparent(
  dragged: readonly EntityData[],
  targetId: string,
  tasksById: ReadonlyMap<string, TaskEntityWithProperties>
): TaskEntityWithProperties[] {
  const tasks: TaskEntityWithProperties[] = dragged.filter(isTaskEntity);
  const makesLoop = tasks.some(
    (task) =>
      task.id === targetId || isTaskDescendant(targetId, task.id, tasksById)
  );
  if (makesLoop) return [];
  return tasks.filter((task) => taskParentId(task) !== targetId);
}
