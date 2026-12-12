import { searchBase } from '@app/features/next-soup/queries/embedded-search';
import { buildSoupSearchRequest } from '@app/features/next-soup/queries/search-request';
import { soupSearchMatchType } from '@app/features/soup/search/create-search-state';
import { ENABLE_SEARCH_SERVICE } from '@core/constant/featureFlags';
import { filterQuickAccessItems } from '@core/context/quickAccess/entity-search';
import type { EntityBucket, EntityItem } from '@core/context/quickAccess/types';
import type { EntityData } from '@entity';
import { isSearchEntity } from '@entity/types/search';
import { queryReadyGate } from '@queries/gate';
import {
  useSearchSoupQuery,
  validateSearchServiceText,
} from '@queries/soup/search';
import { toDate } from 'date-fns';
import type { Accessor } from 'solid-js';
import type { CommandServiceSearchSource } from './entity-search';

/** Names the search service lists for one typed search. */
const SERVICE_PAGE_SIZE = 25;

const toTimestamp = (value: EntityData['updatedAt']) =>
  value == null ? 0 : toDate(value).getTime();

/** The Quick Access bucket a search result lists under, if Cmd+K lists it. */
export function serviceResultBucket(
  entity: EntityData
): EntityBucket | undefined {
  switch (entity.type) {
    case 'channel':
      return entity.channelType === 'direct_message' ? 'dm' : 'channel';
    case 'document':
      if (entity.subType?.type === 'task') return 'task';
      if (entity.subType?.type === 'snippet') return 'snippet';
      if (entity.subType?.type === 'skill') return 'skill';
      return entity.fileType === 'md' ? 'note' : 'document';
    case 'chat':
    case 'email':
    case 'project':
    case 'initiative':
    case 'agent_session':
    case 'crm_company':
    case 'database':
    case 'form':
    case 'routine':
      return entity.type;
    default:
      return undefined;
  }
}

/** The entity alone, as the cache lists it: rows show a search result's
 * highlighted name and hits, which the cache's own rows never carry. */
function withoutSearch(entity: EntityData): EntityData {
  if (!isSearchEntity(entity)) return entity;
  const { search: _search, ...plain } = entity;
  return plain;
}

/** A search result as the row Quick Access lists for the same item, and
 * looking the same, whichever source listed it. */
export function serviceResultItem(entity: EntityData): EntityItem | undefined {
  const bucket = serviceResultBucket(entity);
  if (!bucket) return undefined;
  return {
    kind: 'entity',
    id: entity.id,
    bucket,
    searchText: entity.name,
    sortTimestamp:
      toTimestamp(entity.viewedAt) || toTimestamp(entity.updatedAt),
    timestamps: {
      viewedAt: entity.viewedAt,
      updatedAt: entity.updatedAt,
      createdAt: entity.createdAt,
    },
    data: withoutSearch(entity),
  };
}

/**
 * Names matching the typed text from the search service, asked only while
 * `active`, the service is on and the text holds something it searches: the
 * same base search as Search, matched on names, as the cache's own search
 * matches them. `types` are the `type:` names a picked category narrows the
 * request to, so its page limit counts only those kinds; none for All.
 */
export function useCommandServiceSearch(
  search: Accessor<string>,
  active: Accessor<boolean>,
  types: Accessor<readonly string[] | undefined>
): CommandServiceSearchSource {
  const isAsking = () =>
    active() &&
    ENABLE_SEARCH_SERVICE &&
    validateSearchServiceText(search().trim());
  const query = useSearchSoupQuery(
    () => {
      const text = search().trim();
      const request = buildSoupSearchRequest(searchBase(), {
        query: [...(types() ?? []).map((type) => `type:${type}`), text].join(
          ' '
        ),
        matchType: soupSearchMatchType(text),
      });
      return {
        params: { page_size: SERVICE_PAGE_SIZE },
        body: { ...request.body, search_on: 'name' },
      };
    },
    () => ({ enabled: isAsking() })
  );
  const items = (): EntityItem[] => {
    // A pending query's data suspends the nearest Suspense boundary when read,
    // which would blank the cache's rows too; disabled ones stay pending.
    if (!isAsking() || !queryReadyGate(query)) return [];
    const rows = query.data.flatMap((entity) => {
      const item = serviceResultItem(entity);
      return item ? [item] : [];
    });
    // While the next query loads, the previous answer stays listed, as far as
    // its names still match the text, as a pending cache search keeps its rows.
    return query.isPlaceholderData
      ? (filterQuickAccessItems(rows, search(), undefined, {
          unbrokenTermsOnly: true,
        }) as EntityItem[])
      : rows;
  };
  return {
    items,
    isAsking,
    isLoading: () => isAsking() && (query.isPending || query.isFetching),
    error: () => (isAsking() ? query.error : undefined),
  };
}
