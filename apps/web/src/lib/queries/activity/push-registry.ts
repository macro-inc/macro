import type { ActivityEventFieldsFragment } from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';

/** Null means every mounted activity query needs a fresh authorized read. */
export type ActivityInvalidation = ReadonlySet<string> | null;
/**
 * The events an `ActivityUpdates` push carried, when the invalidation is
 * exactly those events; undefined when it comes from anything else (a write,
 * an access change), which names entities but no events.
 */
export type PushedActivityEvents = readonly ActivityEventFieldsFragment[];
type Revalidator = {
  client: () => Client | undefined;
  refresh: (
    entities: ActivityInvalidation,
    events?: PushedActivityEvents
  ) => Promise<unknown> | void;
};
const revalidators = new Set<Revalidator>();

/** Registers a mounted query, scoped to the client that owns its session. */
export function registerActivityRevalidator(
  revalidator: Revalidator
): () => void {
  revalidators.add(revalidator);
  return () => revalidators.delete(revalidator);
}

/** Each mounted observer recovers its own variables and pagination chain. */
export async function revalidateActivityQueries(
  client: Pick<Client, 'subscription' | 'query'>,
  entities: ActivityInvalidation,
  events?: PushedActivityEvents
): Promise<void> {
  await Promise.all(
    [...revalidators].map(async (entry) => {
      if (!revalidators.has(entry) || entry.client() !== client) return;
      try {
        await (entities === null || events === undefined
          ? entry.refresh(entities)
          : entry.refresh(entities, events));
      } catch (error) {
        console.warn('Activity query revalidation failed', error);
      }
    })
  );
}
