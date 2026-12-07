import { PROPERTY_OPTION_IDS } from '../identifiers';

export type TaskStatusCategory =
  | 'backlog'
  | 'unstarted'
  | 'started'
  | 'in_review'
  | 'completed'
  | 'canceled';

/** Authorized status IDs and semantic categories, including retained options. */
export type TaskStatusCategories = ReadonlyMap<string, TaskStatusCategory>;

/** Current built-in metadata; scoped catalogs override individual categories. */
export const BUILTIN_TASK_STATUS_CATEGORIES: TaskStatusCategories = new Map<
  string,
  TaskStatusCategory
>([
  [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED, 'unstarted'],
  [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS, 'started'],
  [PROPERTY_OPTION_IDS.STATUS.IN_REVIEW, 'in_review'],
  [PROPERTY_OPTION_IDS.STATUS.COMPLETED, 'completed'],
  [PROPERTY_OPTION_IDS.STATUS.CANCELED, 'canceled'],
]);

export function builtinStatusCategory(
  statusId: string | undefined
): TaskStatusCategory | undefined {
  return statusId ? BUILTIN_TASK_STATUS_CATEGORIES.get(statusId) : undefined;
}

export function isCompletedCategory(
  category: TaskStatusCategory | undefined
): boolean {
  return category === 'completed';
}

export function isClosedCategory(
  category: TaskStatusCategory | undefined
): boolean {
  return category === 'completed' || category === 'canceled';
}
