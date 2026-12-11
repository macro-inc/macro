import { visibleTreeRows } from '@app/util/tree';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { type Accessor, createMemo } from 'solid-js';
import { buildTaskTree } from '../core/task-tree';
import type {
  TasksDataSource,
  TasksDataSourceItem,
  UseTasksDataSourceOptions,
} from '../queries/use-tasks-query';
import { boardEntity, boardProperty } from './task-board-fixture';

const GROUP = PROPERTY_OPTION_IDS.STATUS.NOT_STARTED;
export const GROUP_ROW = `group:${GROUP}`;
const COLLAPSED_GROUP = PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS;
/** A row's ID is not its task's ID, as in the real data source. */
export const rowOf = (taskId: string) => `row:${taskId}`;

/** A task named after its ID, a subtask of `parentId` when given. */
export function task(id: string, parentId?: string): TaskEntityWithProperties {
  if (!parentId) return boardEntity(id);
  return boardEntity(id, [
    boardProperty(SYSTEM_PROPERTY_IDS.PARENT_TASK, {
      type: 'EntityReference',
      value: [{ entity_id: parentId, entity_type: 'TASK' }],
    }),
  ]);
}

/**
 * The rows the tasks data source gives the list for one group of `tasks`:
 * tree order, tree positions and collapsed rows hidden in the tree layout,
 * input order in the others. Only loading from the service is left out.
 * Give the tasks as an accessor to change them while the list shows.
 */
export function groupSource(
  tasksOrAccessor:
    | TaskEntityWithProperties[]
    | Accessor<TaskEntityWithProperties[]>,
  options: UseTasksDataSourceOptions,
  /** Loaded tasks of a second group, which is collapsed. */
  collapsedGroupTasks: TaskEntityWithProperties[] = []
): TasksDataSource {
  const tasks =
    typeof tasksOrAccessor === 'function'
      ? tasksOrAccessor
      : () => tasksOrAccessor;
  const entries = createMemo(() =>
    options.tree?.() ? buildTaskTree(tasks()) : undefined
  );
  const header: TasksDataSourceItem = {
    kind: 'group-header',
    id: GROUP_ROW,
    groupId: GROUP,
    label: 'Not started',
    count: tasks().length,
  };
  const row = (
    entity: TaskEntityWithProperties,
    groupId: string = GROUP
  ): TasksDataSourceItem => ({
    kind: 'entity',
    id: rowOf(entity.id),
    entity,
    groupId,
  });
  const collapsedHeader: TasksDataSourceItem = {
    kind: 'group-header',
    id: `group:${COLLAPSED_GROUP}`,
    groupId: COLLAPSED_GROUP,
    label: 'In progress',
    count: collapsedGroupTasks.length,
  };
  const collapsedGroup =
    collapsedGroupTasks.length > 0 ? [collapsedHeader] : [];
  // A memo, as in the real source: a row keeps its identity, and so its
  // mounted row and open menu, until the rows change.
  const items = createMemo(() => {
    if (!options.isGroupExpanded(GROUP)) return [header, ...collapsedGroup];
    const tree = entries();
    const shown = tree
      ? visibleTreeRows(tree, options.isTaskCollapsed ?? (() => false)).map(
          (entry) => entry.task
        )
      : tasks();
    return [header, ...shown.map((task) => row(task)), ...collapsedGroup];
  });
  return {
    items,
    // Every loaded row, whatever is collapsed.
    boardRows: () => [
      header,
      ...tasks().map((task) => row(task)),
      ...collapsedGroup,
      ...collapsedGroupTasks.map((task) => row(task, COLLAPSED_GROUP)),
    ],
    treeMeta: (rowId) =>
      entries()?.find((entry) => rowOf(entry.task.id) === rowId),
    isLoading: () => false,
    isFetching: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    refresh: async () => {},
    hasMore: () => false,
    loadMore: async () => {},
    loadMoreGroup: async () => {},
    sortsSearchResults: false,
  };
}
