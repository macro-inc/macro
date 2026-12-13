import { addUnique, removeValue } from '@app/lib/signals/store-array-updaters';
import { batch } from 'solid-js';
import type { SetStoreFunction } from 'solid-js/store';
import type { TasksViewState } from '../types';

/**
 * How many levels of the tree show open: 1 to `TASK_TREE_DEPTH_MAX`, or
 * `TASK_TREE_DEPTH_ALL`, a depth no tree reaches.
 */
export const TASK_TREE_DEPTH_MIN = 1;
export const TASK_TREE_DEPTH_MAX = 6;
export const TASK_TREE_DEPTH_ALL = 99;
export const TASK_TREE_DEPTH_DEFAULT = 1;

type ExpansionState = Pick<
  TasksViewState,
  'collapsedTaskIds' | 'expandedTaskIds' | 'treeDepth'
>;

/** The levels the tree shows open unless a person opened or closed a task. */
export function taskTreeDepth(state: Pick<TasksViewState, 'treeDepth'>) {
  return state.treeDepth ?? TASK_TREE_DEPTH_DEFAULT;
}

/**
 * Whether the tree hides a task's subtasks. A task a person closed or opened
 * stays so; any other task is open while it is less than `treeDepth` levels
 * deep (0 is the top level). With depth 1, top-level tasks show their
 * subtasks and every deeper task starts closed.
 */
export function isTaskTreeCollapsed(
  state: ExpansionState,
  taskId: string,
  depth: number
): boolean {
  if (state.collapsedTaskIds.includes(taskId)) return true;
  if (state.expandedTaskIds?.includes(taskId)) return false;
  return depth >= taskTreeDepth(state);
}

/** Opens or closes a task's subtasks, whatever the depth would give it. */
export function setTaskTreeExpanded(
  setState: SetStoreFunction<TasksViewState>,
  taskId: string,
  expanded: boolean
) {
  batch(() => {
    setState(
      'collapsedTaskIds',
      expanded ? removeValue(taskId) : addUnique(taskId)
    );
    setState(
      'expandedTaskIds',
      expanded ? addUnique(taskId) : removeValue(taskId)
    );
  });
}

/**
 * Sets how many levels show open, and forgets the tasks a person opened or
 * closed, so the tree shows exactly that depth.
 */
export function setTaskTreeDepth(
  setState: SetStoreFunction<TasksViewState>,
  depth: number
) {
  batch(() => {
    setState('treeDepth', depth);
    setState('collapsedTaskIds', []);
    setState('expandedTaskIds', []);
  });
}
