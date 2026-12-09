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

function deletesCall(patch: SoupPatch): boolean {
  return (
    patch.__typename === 'GraphqlCacheDeletion' &&
    patch.graphqlTypeName === 'GraphqlSoupCall'
  );
}

/** The `soupItemKey` of each call a patch updates. */
function updatedCallKeys(patches: readonly SoupPatch[]): string[] {
  return patches.flatMap((patch) =>
    patch.__typename === 'SoupUpdated' &&
    patch.item.__typename === 'GraphqlSoupCall'
      ? [`${patch.item.__typename}:${patch.item.id}`]
      : []
  );
}

/** Whether a list's call filter reads call fields an update can change. */
function filtersCalls(input: unknown): boolean {
  return soupInputFilters(input)?.callFilter != null;
}

/**
 * Keep unmaintained call lists current with the server's viewer-scoped patch.
 * This also covers engines that predate the call partition. Once the cache
 * took the patch, a list that already shows every updated call and does not
 * filter calls shows the new fields from the cache, with its membership
 * unchanged, so it reads nothing; a start it does not show yet, a removal,
 * or a list filtering calls by their fields still reads again.
 */
export async function revalidateCallListsForSoupUpdates(
  patches: readonly SoupPatch[],
  cacheEffectsApplied = false
): Promise<void> {
  const updated = updatedCallKeys(patches);
  const deleted = patches.some(deletesCall);
  if (!deleted && updated.length === 0) return;
  await refreshActiveGraphqlSoupQueries({
    where: (input, query) =>
      inputCanIncludeCalls(input) &&
      (deleted ||
        !cacheEffectsApplied ||
        filtersCalls(input) ||
        !updated.every((key) => query.holds?.(key) === true)),
    unmaintainedOnly: true,
  });
}
