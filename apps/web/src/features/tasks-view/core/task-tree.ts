import type { TaskEntityWithProperties } from '@entity/types/entity';
import { getTaskReferencedEntityIds } from '@entity/utils/task-entity-references';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';

/** One row of the tree layout: a task and where it sits under its parents. */
export type TaskTreeEntry<T> = {
  task: T;
  /** 0 for a top-level row. */
  depth: number;
  /** Rows nested directly under this one in the same input list. */
  childCount: number;
  /** Rows this row is nested under, nearest last. */
  ancestorIds: string[];
  /** The task has a Parent task that is not in the input list. */
  detachedParentId?: string;
};

/** The task's Parent task. Subtasks is the server's mirror and is never read. */
export function taskParentId(
  task: TaskEntityWithProperties
): string | undefined {
  return getTaskReferencedEntityIds(task, SYSTEM_PROPERTY_IDS.PARENT_TASK)[0];
}

/**
 * The tasks whose parent chain leads back to themselves. The server rejects
 * only a direct cycle, so a longer loop can be stored.
 */
function tasksInParentLoop(
  parentIds: ReadonlyMap<string, string | undefined>
): Set<string> {
  const looping = new Set<string>();
  const walked = new Set<string>();
  for (const start of parentIds.keys()) {
    const path: string[] = [];
    const onPath = new Set<string>();
    let current: string | undefined = start;
    while (
      current !== undefined &&
      !walked.has(current) &&
      !onPath.has(current)
    ) {
      path.push(current);
      onPath.add(current);
      current = parentIds.get(current);
    }
    if (current !== undefined && onPath.has(current)) {
      for (const id of path.slice(path.indexOf(current))) looping.add(id);
    }
    for (const id of path) walked.add(id);
  }
  return looping;
}

/**
 * `tasks` as tree rows, depth first. A task nests under its parent only when
 * the parent is in `tasks`; top-level rows and siblings keep the input order.
 * A task in a parent loop is a top-level row, so every task appears once.
 */
export function buildTaskTree<T extends TaskEntityWithProperties>(
  tasks: readonly T[]
): TaskTreeEntry<T>[] {
  const tasksById = new Map<string, T>();
  for (const task of tasks) {
    if (!tasksById.has(task.id)) tasksById.set(task.id, task);
  }
  const storedParentIds = new Map<string, string | undefined>();
  const listedParentIds = new Map<string, string | undefined>();
  for (const task of tasksById.values()) {
    const parentId = taskParentId(task);
    storedParentIds.set(task.id, parentId);
    listedParentIds.set(
      task.id,
      parentId !== undefined && tasksById.has(parentId) ? parentId : undefined
    );
  }
  const looping = tasksInParentLoop(listedParentIds);

  const childrenById = new Map<string, T[]>();
  const topLevel: T[] = [];
  for (const task of tasksById.values()) {
    const parentId = listedParentIds.get(task.id);
    if (parentId === undefined || looping.has(task.id)) {
      topLevel.push(task);
      continue;
    }
    const siblings = childrenById.get(parentId);
    if (siblings) siblings.push(task);
    else childrenById.set(parentId, [task]);
  }

  // An explicit stack: the server sets no depth limit, so recursion could
  // overflow on a long chain.
  const entries: TaskTreeEntry<T>[] = [];
  const pending = topLevel
    .map((task) => ({ task, ancestorIds: [] as string[] }))
    .reverse();
  for (let next = pending.pop(); next; next = pending.pop()) {
    const { task, ancestorIds } = next;
    const children = childrenById.get(task.id) ?? [];
    const storedParentId = storedParentIds.get(task.id);
    entries.push({
      task,
      depth: ancestorIds.length,
      childCount: children.length,
      ancestorIds,
      ...(storedParentId !== undefined &&
        !tasksById.has(storedParentId) && { detachedParentId: storedParentId }),
    });
    for (const child of children.toReversed()) {
      pending.push({ task: child, ancestorIds: [...ancestorIds, task.id] });
    }
  }
  return entries;
}

/** `entries` without the rows nested under a collapsed row, at any depth. */
export function visibleTaskTree<T>(
  entries: readonly TaskTreeEntry<T>[],
  isCollapsed: (taskId: string) => boolean
): TaskTreeEntry<T>[] {
  return entries.filter((entry) => !entry.ancestorIds.some(isCollapsed));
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
  const parentOf = (id: string) => {
    const task = tasksById.get(id);
    return task && taskParentId(task);
  };
  const ancestorIds: string[] = [];
  const seen = new Set([taskId]);
  let current = parentOf(taskId);
  while (current !== undefined && !seen.has(current)) {
    ancestorIds.push(current);
    seen.add(current);
    current = parentOf(current);
  }
  return ancestorIds;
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
