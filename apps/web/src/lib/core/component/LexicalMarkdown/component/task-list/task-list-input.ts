import { NIL_UUID } from '@app/features/soup/filters/facets';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import {
  getTaskAssigneeIds,
  getTaskDueDate,
  getTaskPriorityOptionId,
  getTaskStatusCategory,
  getTaskStatusOptionId,
} from '@entity/utils/task-properties';
import type { TaskStatusCategories } from '@property/utils/task-status';
import {
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  joinTrees,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type { TaskInfo } from '../../plugins/checklist-controls/model';

/** Every target but documents matches the nil ID, so only tasks list. */
const NON_TASK_TREES: GraphqlTargetTrees = {
  calf: literalTree({ id: NIL_UUID }),
  callf: literalTree({ callId: NIL_UUID }),
  ccf: literalTree({ id: NIL_UUID }),
  cf: literalTree({ chatId: NIL_UUID }),
  chanf: literalTree({ channelId: NIL_UUID }),
  cthf: literalTree({ threadId: NIL_UUID }),
  ef: literalTree({ threadId: NIL_UUID }),
  fef: literalTree({ id: NIL_UUID }),
  pf: literalTree({ projectId: NIL_UUID }),
};

/**
 * The tasks a document's checklist mentions, by ID, newest update first.
 * With none, the list matches nothing.
 */
export function taskListSoupInput(
  taskIds: readonly string[]
): SoupInitialInput {
  const ids = taskIds.length > 0 ? taskIds : [NIL_UUID];
  return {
    limit: 200,
    expand: true,
    sortMethod: 'UPDATED_AT',
    sortDirection: 'DESC',
    filters: graphqlTargetFilters({
      ...NON_TASK_TREES,
      // Joined left to right, `(a | b) | c`.
      df: ids
        .map((id) => literalTree({ id }))
        .reduce((left, right) => joinTrees('or', left, right)),
    }),
  };
}

/** Adapt a resolved task with its authorized catalog into the checklist's input model. */
export function taskListTaskInfo(
  task: TaskEntityWithProperties,
  categories: TaskStatusCategories
): TaskInfo {
  return {
    statusOptionId: getTaskStatusOptionId(task) ?? null,
    statusCategory: getTaskStatusCategory(task, categories),
    priorityOptionId: getTaskPriorityOptionId(task) ?? null,
    assigneeIds: getTaskAssigneeIds(task),
    due: getTaskDueDate(task) ?? null,
  };
}
