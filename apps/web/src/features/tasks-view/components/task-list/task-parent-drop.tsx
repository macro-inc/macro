import { removeValue } from '@app/lib/signals/store-array-updaters';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type CreateEntityDropTarget,
  createEntityDropTargets,
  draggedSelectionClearer,
  type EntityDropTarget,
  type TaskEntityWithProperties,
} from '@entity';
import { useDragDropContext } from '@thisbeyond/solid-dnd';
import {
  type Accessor,
  createContext,
  createMemo,
  type ParentProps,
  useContext,
} from 'solid-js';
import { tasksToReparent } from '../../core/task-reparent';
import { createTaskReparent } from '../../primitives/create-task-reparent';
import { useTasksView } from '../../tasks-view-context';

/**
 * Drop handling for one task list: a task dropped on a task row becomes its
 * subtask, under the rules of `tasksToReparent`. The rows share one loaded
 * task index and one save, so a row costs only its droppable. Returns
 * undefined outside the app's DragDropProvider, where there is nothing to
 * drag.
 */
function createTaskParentDropTargets():
  | CreateEntityDropTarget<string>
  | undefined {
  const context = useDragDropContext();
  if (!context) return undefined;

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

  return createEntityDropTargets(context, 'task-parent-drop', {
    /** The dragged tasks that a drop on `targetId` makes its subtasks. */
    accepted: (data, targetId: string) => {
      // An Alt drag is a copy, and a task has one parent.
      if (data.operation() !== 'move') return [];
      const dragged = data.selection?.entities() ?? [data];
      return tasksToReparent(dragged, targetId, loadedTasks());
    },
    onDrop: (tasks, targetId, data) => {
      // The rows move under the target before the server answers, so its
      // subtasks show at once. The selection waits for the answer.
      setState('collapsedTaskIds', removeValue(targetId));
      const clearSelection = draggedSelectionClearer(data);
      const save = async () => {
        if (await reparent(tasks, targetId)) clearSelection();
      };
      fireAndForget(save(), 'task-parent-drop');
    },
  });
}

const TaskParentDropTargets = createContext<CreateEntityDropTarget<string>>();

/** Lets the task rows inside it take dropped tasks as their subtasks. */
export function TaskParentDropProvider(props: ParentProps) {
  return (
    <TaskParentDropTargets.Provider value={createTaskParentDropTargets()}>
      {props.children}
    </TaskParentDropTargets.Provider>
  );
}

/**
 * A task row's drop target for tasks that become its subtasks. Undefined
 * outside a `TaskParentDropProvider`: the row then takes no such drop.
 */
export function createTaskParentDropTarget(
  taskId: Accessor<string>
): EntityDropTarget | undefined {
  return useContext(TaskParentDropTargets)?.(taskId);
}
