import { removeValue } from '@app/lib/signals/store-array-updaters';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  draggedSelectionClearer,
  isEntityDragData,
  type TaskEntityWithProperties,
} from '@entity';
import { createDroppable, useDragDropContext } from '@thisbeyond/solid-dnd';
import {
  type Accessor,
  createContext,
  createMemo,
  createUniqueId,
  onCleanup,
  type ParentProps,
  useContext,
} from 'solid-js';
import { tasksToReparent } from '../../core/task-reparent';
import { createTaskReparent } from '../../primitives/create-task-reparent';
import { useTasksView } from '../../tasks-view-context';

type TaskParentDropTarget = {
  ref: (element: HTMLElement) => void;
  /** A drag that the task can take as subtasks is over the row. */
  isOver: Accessor<boolean>;
};

type CreateTaskParentDropTarget = (
  taskId: Accessor<string>
) => TaskParentDropTarget;

/**
 * Drop handling for one task list: a task dropped on a task row becomes its
 * subtask, under the rules of `tasksToReparent`. The rows share one loaded
 * task index and one save, so a row costs only its droppable. Returns
 * undefined outside the app's DragDropProvider, where there is nothing to
 * drag.
 */
function createTaskParentDropTargets(): CreateTaskParentDropTarget | undefined {
  const context = useDragDropContext();
  if (!context) return undefined;
  const [dragState, { onDragEnd }] = context;

  const { source, setState } = useTasksView();
  const { reparent } = createTaskReparent();
  const targets = new Map<string | number, Accessor<string>>();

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

  /** The dragged tasks that a drop on `targetId` makes its subtasks. */
  const tasksToDrop = (
    data: unknown,
    targetId: string
  ): TaskEntityWithProperties[] => {
    if (!isEntityDragData(data)) return [];
    // An Alt drag is a copy, and a task has one parent.
    if (data.operation() !== 'move') return [];
    const dragged = data.selection?.entities() ?? [data];
    return tasksToReparent(dragged, targetId, loadedTasks());
  };

  onDragEnd(({ draggable, droppable }) => {
    const data = draggable.data;
    if (!droppable || !isEntityDragData(data)) return;
    const targetId = targets.get(droppable.id)?.();
    if (targetId === undefined) return;
    const tasks = tasksToDrop(data, targetId);
    if (tasks.length === 0) return;

    // The rows move under the target before the server answers, so its
    // subtasks show at once. The selection waits for the answer.
    setState('collapsedTaskIds', removeValue(targetId));
    const clearSelection = draggedSelectionClearer(data);
    const save = async () => {
      if (await reparent(tasks, targetId)) clearSelection();
    };
    fireAndForget(save(), 'task-parent-drop');
  });

  return (taskId) => {
    const takesDrag = () =>
      tasksToDrop(dragState.active.draggable?.data, taskId()).length > 0;
    const droppableId = `task-parent-drop:${createUniqueId()}`;
    const droppable = createDroppable(droppableId, {
      isDropTargetDisabled: () => !takesDrag(),
    });
    targets.set(droppableId, taskId);
    onCleanup(() => targets.delete(droppableId));

    return {
      ref: droppable.ref,
      isOver: () => droppable.isActiveDroppable && takesDrag(),
    };
  };
}

const TaskParentDropTargets = createContext<CreateTaskParentDropTarget>();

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
): TaskParentDropTarget | undefined {
  return useContext(TaskParentDropTargets)?.(taskId);
}
