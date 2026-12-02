import type { TaskStatusCategory } from '@service-properties/generated/schemas/taskStatusCategory';

/** Semantic aliases are distinct from exact builtin status tokens. */
export type TaskStatusCategoryOperator = {
  kind: 'task-status-category';
  category: TaskStatusCategory;
};

const ALIASES = new Map<string, readonly TaskStatusCategory[]>([
  ['done', ['completed']],
  ['todo', ['unstarted']],
  ['to_do', ['unstarted']],
  ['open', ['backlog', 'unstarted', 'started', 'in_review']],
]);

export const TASK_STATUS_CATEGORY_NAMES = [...ALIASES.keys()];

export function taskStatusCategoryOperators(
  value: string
): TaskStatusCategoryOperator[] | undefined {
  return ALIASES.get(value)?.map((category) => ({
    kind: 'task-status-category',
    category,
  }));
}
