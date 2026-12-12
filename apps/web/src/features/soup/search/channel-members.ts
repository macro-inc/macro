import { readCachedChannelOutsideMembers } from '@queries/channel/graphql';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import type { SearchContextValue } from './context';
import type { CreateSearchStateOptions } from './create-search-state';

/** Who is in the channels a search lists, for the member shown beside a
 * channel's name: the local pool's rows, the viewer, and the device's cache
 * for the search service's channels the pool has no outside members for. */
export type SearchMemberSources = Pick<
  CreateSearchStateOptions,
  'localPool' | 'viewerId' | 'readChannelOutsideMembers'
>;

/** The outside members the device's cache holds for channels, by id, or
 * undefined before the device has a cache. */
export const readChannelOutsideMembers: NonNullable<
  CreateSearchStateOptions['readChannelOutsideMembers']
> = async (channelIds) => {
  const cacheHost = getGraphqlSoupCacheHost();
  return cacheHost
    ? readCachedChannelOutsideMembers(cacheHost, channelIds)
    : undefined;
};

/** A search with no pool of its own holds the app's without marking it
 * searching: a searching pool rereads the cache on every cache change. */
export function searchMemberSources(
  search: Pick<SearchContextValue, 'entityPool'> | undefined,
  viewerId: CreateSearchStateOptions['viewerId']
): SearchMemberSources {
  return {
    localPool: search?.entityPool(() => false),
    viewerId,
    readChannelOutsideMembers,
  };
}
