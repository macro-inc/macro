import type { TaskStatusCategory } from '@service-properties/generated/schemas/taskStatusCategory';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import { BUILTIN_TASK_STATUSES } from '../task-statuses.generated';
import type { PropertyOption } from '../types';

export type TaskStatusCategories = ReadonlyMap<string, TaskStatusCategory>;

/** Build once from the authorized catalog, including retained nonselectable statuses. */
export function taskStatusCategories(
  options: readonly PropertyOption[]
): TaskStatusCategories {
  const categories = new Map<string, TaskStatusCategory>();
  for (const option of options) {
    if (option.property_definition_id !== SYSTEM_PROPERTY_IDS.STATUS) continue;
    const status = option.status_metadata;
    if (status?.id === option.id) categories.set(option.id, status.category);
  }
  return categories;
}
/** Builtin metadata is generated from the backend, never inferred from a label. */
export function builtinTaskStatusCategory(
  statusId: string | undefined
): TaskStatusCategory | undefined {
  return BUILTIN_TASK_STATUSES.find((status) => status.id === statusId)
    ?.category;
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

/** Compile semantic category filters against the same authorized reader snapshot. */
export function taskStatusIdsForCategory(
  category: TaskStatusCategory,
  categories?: TaskStatusCategories
): string[] {
  const resolved = new Map<string, TaskStatusCategory>(
    BUILTIN_TASK_STATUSES.map((status) => [status.id, status.category])
  );
  for (const [id, value] of categories ?? []) resolved.set(id, value);
  return [...resolved]
    .filter(([, value]) => value === category)
    .map(([id]) => id);
}

export function isActiveWorkCategory(
  category: TaskStatusCategory | undefined
): boolean {
  return category === 'started' || category === 'in_review';
}

export function isUnresolvedCategory(
  category: TaskStatusCategory | undefined
): boolean {
  return category !== undefined && !isClosedCategory(category);
}
