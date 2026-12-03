import type { StatusCategory } from '@service-properties/generated/schemas/statusCategory';

/** Semantic aliases are distinct from exact builtin status tokens. */
export type StatusCategoryOperator = {
  kind: 'task-status-category';
  category: StatusCategory;
};

const ALIASES = new Map<string, readonly StatusCategory[]>([
  ['done', ['completed']],
  ['todo', ['unstarted']],
  ['to_do', ['unstarted']],
  ['open', ['backlog', 'unstarted', 'started', 'in_review']],
]);

export const TASK_STATUS_CATEGORY_NAMES = [...ALIASES.keys()];

export function statusCategoryOperators(
  value: string
): StatusCategoryOperator[] | undefined {
  return ALIASES.get(value)?.map((category) => ({
    kind: 'task-status-category',
    category,
  }));
}
