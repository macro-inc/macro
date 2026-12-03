import type { QueryRevalidation } from '@graphql-cache/exchange/optimistic';
import type { Client } from '@urql/core';
import { NIL } from 'uuid';
import {
  getActiveGraphqlSoupRevalidations,
  refreshActiveGraphqlSoupQueries,
} from '../soup/graphql/active-queries';
import {
  graphqlExprExcludes,
  soupInputFilters,
} from '../soup/graphql/input-readers';

/** Whether a mounted Soup list's filters rule email threads out, as lists of
 * other things do with a nil thread id (project recents, snippets). Such a
 * list never changes when a thread's folder or read state does. */
export function soupFiltersExcludeEmailThreads(filters: unknown): boolean {
  const emailFilter =
    filters && typeof filters === 'object' && 'emailFilter' in filters
      ? filters.emailFilter
      : undefined;
  const tree =
    emailFilter && typeof emailFilter === 'object' && 'tree' in emailFilter
      ? emailFilter.tree
      : undefined;
  return graphqlExprExcludes(tree, (literal) => literal.threadId === NIL);
}

/** The lists a Mail write reads again once it commits: those the cache
 * cannot keep current, less the ones that cannot list an email thread.
 * Reading those again rewrites pages the write cannot change, and each
 * rewrite holds the cache's queue in front of the next Trash or Undo. */
export function getEmailListRevalidations(
  client?: Pick<Client, 'query'>
): QueryRevalidation[] {
  return getActiveGraphqlSoupRevalidations(client, {
    unmaintainedOnly: true,
    skipWhere: soupFiltersExcludeEmailThreads,
  });
}

/** Reads those lists again now, for a write the cache did not queue. */
export const refreshEmailLists = () =>
  refreshActiveGraphqlSoupQueries({
    unmaintainedOnly: true,
    where: (input) => !soupFiltersExcludeEmailThreads(soupInputFilters(input)),
  });
