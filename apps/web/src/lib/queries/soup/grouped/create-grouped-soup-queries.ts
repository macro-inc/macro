import type { GroupMeta } from '@queries/soup/grouped/types';
import type {
  SoupApiItemFilter,
  SoupAstItemsData,
  SoupAstItemsGroupedPage,
  SoupEntityFilter,
} from '@queries/soup/items';
import type { Accessor } from 'solid-js';
import type { GroupedSoupPaging } from '../graphql/create-grouped-soup-live-query';
import { createGraphqlGroupedSoupQueries } from './graphql/create-graphql-grouped-soup-queries';

export type { GroupQueryData } from './graphql/create-graphql-grouped-soup-queries';

type InitialGroupPage = {
  cachedMail?: boolean;
  /** REST rows, by id. */
  items?: SoupAstItemsGroupedPage['items'];
  /** GraphQL rows, already mapped by the parent projection. */
  entitiesById?: SoupAstItemsData['entitiesById'];
  groups: GroupMeta[];
};

export type CreateGroupedSoupQueriesArgs = {
  groupedPaging?: Accessor<GroupedSoupPaging | undefined>;
  initialPage: Accessor<InitialGroupPage | undefined>;
  queryOptions: Accessor<{
    enabled?: boolean;
    meta?: {
      itemFilter?: SoupApiItemFilter;
      /** Gates optimistic cache inserts only — fetched rows never run through it. */
      insertFilter?: SoupApiItemFilter;
    };
    /** The view filter for GraphQL group readers, which hold entities. */
    entityFilter?: SoupEntityFilter;
  }>;
};

/**
 * Per-group readers over a grouped Soup list: each projects its group from
 * the list's pages and loads more through the list's grouped paging.
 */
export function createGroupedSoupQueries(args: CreateGroupedSoupQueriesArgs) {
  return createGraphqlGroupedSoupQueries({
    groupedPaging: args.groupedPaging,
    initialPage: args.initialPage,
    enabled: () => args.queryOptions().enabled === true,
    entityFilter: () => args.queryOptions().entityFilter,
  });
}
