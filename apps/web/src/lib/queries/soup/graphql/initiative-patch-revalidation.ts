import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];
type SoupClient = Pick<Client, 'subscription' | 'query'>;
type ProjectChanges = {
  updated: ReadonlySet<string>;
  deleted: ReadonlySet<string>;
};
type Reader = {
  client: () => SoupClient;
  matches: (changes: ProjectChanges) => boolean;
  refresh: () => Promise<unknown> | void;
};

const readers = new Set<Reader>();

/** Track an active read of project edges that are absent from Soup patches. */
export function registerInitiativePatchReader(reader: Reader): () => void {
  readers.add(reader);
  return () => readers.delete(reader);
}

/** Reread the project edges a patch can affect, or recover after reconnect. */
export async function refreshInitiativePatchReaders(
  client: SoupClient,
  patches: readonly SoupPatch[] | null
) {
  const updated = new Set<string>();
  const deleted = new Set<string>();
  for (const patch of patches ?? []) {
    if (patch.__typename === 'GraphqlCacheDeletion') {
      if (patch.graphqlTypeName === 'GraphqlSoupInitiative')
        deleted.add(patch.entityId);
    } else if (patch.item.__typename === 'GraphqlSoupInitiative') {
      updated.add(patch.item.id);
    }
  }
  if (patches !== null && updated.size === 0 && deleted.size === 0) return;

  await Promise.all(
    [...readers].map(async (reader) => {
      if (!readers.has(reader) || reader.client() !== client) return;
      if (patches !== null && !reader.matches({ updated, deleted })) return;
      try {
        await reader.refresh();
      } catch (error) {
        console.warn('Project query revalidation failed', error);
      }
    })
  );
}
