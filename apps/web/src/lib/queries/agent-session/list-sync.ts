import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import {
  graphqlExprExcludes,
  soupInputFilters,
} from '@queries/soup/graphql/input-readers';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
import { NIL as NIL_UUID } from 'uuid';

/**
 * Whether a registered Soup list can contain agent sessions.
 * Sessions are opt-in: the server lists them only for a present session
 * filter (`opted_in` in `pg_soup_repo/agent_session.rs`), or for a favorites
 * list, whose favorite session ids it adds itself (`soup` `favorites.rs`).
 */
export function inputCanIncludeAgentSessions(input: unknown): boolean {
  const filters = soupInputFilters(input);
  if (!filters) return false;
  if (filters.favoritesOnly === true) return true;
  return (
    filters.agentSessionFilter != null &&
    !graphqlExprExcludes(
      filters.agentSessionFilter,
      (literal) => literal.id === NIL_UUID
    )
  );
}

/** Clients without the cache do not attach the Soup updates stream. */
export async function revalidateAgentSessionListsWithoutSoup(): Promise<void> {
  if (getGraphqlCacheHost()) return;
  await refreshActiveGraphqlSoupQueries({
    where: inputCanIncludeAgentSessions,
  });
}
