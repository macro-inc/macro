import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { refreshActiveGraphqlSoupQueries } from './active-queries';
import {
  graphqlExprExcludes,
  soupInitialOf,
  soupInputFilters,
} from './input-readers';

const NIL_UUID = '00000000-0000-0000-0000-000000000000';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

/** Whether a registered Soup list can contain calls. Mirrors
 * `item_filter_index`: only a positive nil call ID, possibly AND-ed with
 * anything, proves a call filter selects nothing. */
export function inputCanIncludeCalls(input: unknown): boolean {
  return (
    soupInitialOf(input) !== undefined &&
    !graphqlExprExcludes(
      soupInputFilters(input)?.callFilter,
      (literal) => literal.callId === NIL_UUID
    )
  );
}

function updatesCall(patch: SoupPatch): boolean {
  if (patch.__typename === 'GraphqlCacheDeletion') {
    return patch.graphqlTypeName === 'GraphqlSoupCall';
  }
  return (
    patch.__typename === 'SoupUpdated' &&
    patch.item.__typename === 'GraphqlSoupCall'
  );
}

/**
 * Keep unmaintained call lists current with the server's viewer-scoped patch.
 * This also covers engines that predate the call partition.
 */
export async function revalidateCallListsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  if (!patches.some(updatesCall)) return;
  await refreshActiveGraphqlSoupQueries({
    where: inputCanIncludeCalls,
    unmaintainedOnly: true,
  });
}
