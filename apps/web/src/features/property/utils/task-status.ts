import type { StatusCategory } from '@service-properties/generated/schemas/statusCategory';
import { BUILTIN_TASK_STATUSES } from '../task-statuses.generated';
import type { PropertyOption } from '../types';

export type TaskStatusCategory = StatusCategory;
/** Authorized status IDs and semantic categories, including retained options. */
export type TaskStatusCategories = ReadonlyMap<string, TaskStatusCategory>;

/** Build once from the authorized catalog, including retained nonselectable statuses. */
export function taskStatusCategories(
  options: readonly PropertyOption[]
): TaskStatusCategories {
  const categories = new Map<string, StatusCategory>();
  for (const option of options) {
    const status = option.status;
    if (status) categories.set(option.id, status.category);
  }
  return categories;
}

/** Builtin metadata is generated from the backend, never inferred from a label. */
export const BUILTIN_TASK_STATUS_CATEGORIES: TaskStatusCategories = new Map(
  BUILTIN_TASK_STATUSES.map((status) => [status.id, status.category])
);

export function builtinStatusCategory(
  statusId: string | undefined
): StatusCategory | undefined {
  return statusId ? BUILTIN_TASK_STATUS_CATEGORIES.get(statusId) : undefined;
}

export function isCompletedCategory(
  category: StatusCategory | undefined
): boolean {
  return category === 'completed';
}

export function isClosedCategory(
  category: StatusCategory | undefined
): boolean {
  return category === 'completed' || category === 'canceled';
}

/** Compile semantic category filters against the same authorized reader snapshot. */
export function taskStatusIdsForCategory(
  category: StatusCategory,
  categories?: TaskStatusCategories
): string[] {
  const resolved = new Map(BUILTIN_TASK_STATUS_CATEGORIES);
  for (const [id, value] of categories ?? []) resolved.set(id, value);
  return [...resolved]
    .filter(([, value]) => value === category)
    .map(([id]) => id);
}

export function isActiveWorkCategory(
  category: StatusCategory | undefined
): boolean {
  return category === 'started' || category === 'in_review';
}

export function isUnresolvedCategory(
  category: StatusCategory | undefined
): boolean {
  return category !== undefined && !isClosedCategory(category);
}
