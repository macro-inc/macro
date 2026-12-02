import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

const readers = new Set<() => Promise<unknown> | void>();

/**
 * Registers a mounted project list the normalized cache cannot keep current
 * (`ProjectSoup`: its rows carry counts and membership no patch updates).
 * Returns its cleanup.
 */
export function registerInitiativeListReader(
  refresh: () => Promise<unknown> | void
): () => void {
  readers.add(refresh);
  return () => readers.delete(refresh);
}

function changesInitiative(patch: SoupPatch): boolean {
  if (patch.__typename === 'GraphqlCacheDeletion')
    return patch.graphqlTypeName === 'GraphqlSoupInitiative';
  return (
    patch.__typename === 'SoupUpdated' &&
    patch.item.__typename === 'GraphqlSoupInitiative'
  );
}

/**
 * A project created, shared with the viewer, changed or deleted reaches the
 * viewer as a Soup patch; mounted project lists read again for it. Patches
 * about anything else read nothing.
 */
export async function revalidateInitiativeListsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  if (!patches.some(changesInitiative)) return;
  await Promise.all(
    [...readers].map(async (refresh) => {
      try {
        await refresh();
      } catch (error) {
        console.warn('Project list revalidation failed', error);
      }
    })
  );
}
