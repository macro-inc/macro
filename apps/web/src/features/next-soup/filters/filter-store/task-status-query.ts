import { type EntityData, isTaskEntity } from '@entity/types/entity';
import {
  getStatusCategory,
  getTaskStatusOptionId,
} from '@entity/utils/task-properties';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { StatusCategory } from '@service-properties/generated/schemas/statusCategory';
import type { Query } from './types';

/** Evaluate stored status conditions without converting legacy exact IDs into category intent. */
export function taskStatusMatchesQuery(
  entity: EntityData,
  query: Query | undefined,
  categories?: TaskStatusCategories
): boolean | undefined {
  if (!query) return undefined;
  const include = (query.include?.properties ?? [])
    .filter(
      (property) =>
        property.propertyId === SYSTEM_PROPERTY_IDS.STATUS &&
        property.type === 'select'
    )
    .map((property) => property.value);
  const exclude = (query.exclude?.properties ?? [])
    .filter(
      (property) =>
        property.propertyId === SYSTEM_PROPERTY_IDS.STATUS &&
        property.type === 'select'
    )
    .map((property) => property.value);
  const intent = query.taskStatusCategories;
  const includedCategories = intent?.include ?? [];
  const excludedCategories = intent?.exclude ?? [];
  const hasIntent =
    includedCategories.length > 0 || excludedCategories.length > 0;
  if (!include.length && !exclude.length && !hasIntent) return undefined;
  if (!isTaskEntity(entity)) return hasIntent ? false : undefined;
  if (
    [...includedCategories, ...excludedCategories].some(
      (category) => !Object.hasOwn(StatusCategory, category)
    )
  )
    return false;

  const id = getTaskStatusOptionId(entity);
  const explicitlyIncluded = id !== undefined && include.includes(id);
  if (include.length && !explicitlyIncluded) return false;
  if (id !== undefined && exclude.includes(id) && !explicitlyIncluded)
    return false;
  const category = getStatusCategory(entity, categories);
  const categoryIncluded =
    category !== undefined && includedCategories.includes(category);
  if (includedCategories.length && !categoryIncluded) return false;
  return (
    category === undefined ||
    !excludedCategories.includes(category) ||
    categoryIncluded ||
    explicitlyIncluded
  );
}
