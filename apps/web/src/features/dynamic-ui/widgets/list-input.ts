import {
  compileGraphqlFilterTrees,
  defineQueryFilters,
  groupedSoupInputFromTrees,
  type Query,
  queryStateFrom,
  soupInputFromTrees,
} from '@app/features/next-soup/filters/filter-store';
import type { TaskStatusCategories } from '@property/utils/task-status';
import type { GroupByField } from '@queries/soup/grouped/types';
import type { SoupItemsInput } from '@queries/soup/items';
import type { GroupBy } from '../generated/types';

const GROUP_BY_BY_NAME: Record<GroupBy, GroupByField> = {
  date: { type: 'date' },
  entity_type: { type: 'entity_type' },
  project: { type: 'project' },
};

const LIST_LIMIT = 200;

/**
 * A list widget's Soup input. `defineQueryFilters` matches nothing in the
 * targets the query does not name, so the list never reads every item.
 * Grouped Soup cannot read a mailbox view; such a list shows its rows
 * ungrouped instead of failing.
 */
export function listSoupInput(
  query: Query,
  groupBy: GroupBy | undefined,
  categories?: TaskStatusCategories
): SoupItemsInput {
  const trees = compileGraphqlFilterTrees(
    queryStateFrom(defineQueryFilters(query)),
    categories
  );
  return groupBy && trees.emailView === undefined
    ? groupedSoupInputFromTrees(trees, GROUP_BY_BY_NAME[groupBy], {
        limit: LIST_LIMIT,
      })
    : soupInputFromTrees(trees, { limit: LIST_LIMIT }).initial;
}
