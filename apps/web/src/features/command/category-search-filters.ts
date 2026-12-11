import type { SearchIndexId } from '@app/features/next-soup/core/search-filters';
import { SEARCH_INDEX_SEEDS } from '@app/features/next-soup/core/search-query';
import type { SetPredicatesInput } from '@app/features/next-soup/filters/filter-store/predicates-store';
import type { Query } from '@app/features/next-soup/filters/filter-store/types';
import type { Bucket } from '@core/context/quickAccess';
import type { EntitySearchCategory } from './queries/entity-search';

type CategorySearchFilters = {
  filters: Query;
  clientFilters: SetPredicatesInput<string>;
};

// Each Cmd+K category maps to a search-view index type: the `type:` the
// Search field opens with, or without typed search the Type: chip of its
// filter row. Cmd+K DMs
// maps to the same channels index as Channels for now; channelType-based
// narrowing (DMs vs non-DMs) is left for a follow-up once the search
// backend honors it.
const CATEGORY_TO_INDEX: Partial<
  Record<EntitySearchCategory | 'commands', SearchIndexId>
> = {
  email: 'email',
  people: 'channels',
  channels: 'channels',
  dms: 'channels',
  documents: 'document-or-file',
  tasks: 'task',
  chats: 'agent',
};

/** The Search view type a Cmd+K category searches, if it has one. */
export function categorySearchIndex(
  category: EntitySearchCategory | 'commands'
): SearchIndexId | undefined {
  return CATEGORY_TO_INDEX[category];
}

/** The Search view filters a Cmd+K category opens, without typed search. */
export function getCategorySearchFilters(
  category: EntitySearchCategory | 'commands'
): CategorySearchFilters | undefined {
  const indexValue = CATEGORY_TO_INDEX[category];
  if (!indexValue) return undefined;

  return {
    filters: SEARCH_INDEX_SEEDS[indexValue],
    clientFilters: { and: ['search-supported'], or: [indexValue] },
  };
}

/** The name results each `type:` narrows the phone's search to. */
const INDEX_TO_CATEGORY: Partial<Record<SearchIndexId, EntitySearchCategory>> =
  {
    email: 'email',
    channels: 'channels',
    'document-or-file': 'documents',
    task: 'tasks',
    agent: 'chats',
  };

/** The name-search category that lists exactly a Search view type, if any. */
export const searchIndexCategory = (index: SearchIndexId) =>
  INDEX_TO_CATEGORY[index];

/** What a category lists beyond its Search view type: Documents lists folders,
 * databases and forms, which `type:doc` leaves out. */
const INDEX_LEAVES_OUT: Partial<Record<SearchIndexId, readonly Bucket[]>> = {
  'document-or-file': ['project', 'database', 'form'],
};

/** The buckets to leave out of a name search narrowed to `index`. */
export const searchIndexLeavesOut = (index: SearchIndexId) =>
  INDEX_LEAVES_OUT[index];

/** What a Search view type lists beyond its category: `type:channel` lists
 * DMs, which the Channels category leaves to DMs. */
const INDEX_ALSO_LISTS: Partial<Record<SearchIndexId, readonly Bucket[]>> = {
  channels: ['dm'],
};

/** The buckets a name search narrowed to `index` lists beyond its category. */
export const searchIndexAlsoLists = (index: SearchIndexId) =>
  INDEX_ALSO_LISTS[index];
