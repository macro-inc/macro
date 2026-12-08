# Query keys

Read when adding a query or mutation key, or when invalidating, cancelling, or matching cached queries.

## Define keys in `keys.ts`

Every query module has a `keys.ts` that builds its keys with `createQueryKeys` from `@lukemorales/query-key-factory` (FE-02).

```ts
import { createQueryKeys } from '@lukemorales/query-key-factory';

export const agentSessionChangesKeys = createQueryKeys('agentSessionChanges', {
  summary: (sessionId: string) => ({ queryKey: [sessionId] }),
  patch: (sessionId: string, changesetId: string) => ({
    queryKey: [sessionId, changesetId],
  }),
});
```

- **DO** read a key through `.queryKey`: `agentSessionChangesKeys.summary(id).queryKey`.
- **DO** match a whole family through `._def`: `{ queryKey: soupKeys.search._def }`.
- **DON'T** write an inline key array in a query or an invalidation (FE-38).
- **DO** put exactly the fetch inputs in the key, no more and no less (FE-50).

## Scope account data by user

Put the user id in the key of an account-scoped read, so a persisted entry is restored only for the account that fetched it.

```ts
export const calendarKeys = createQueryKeys('calendar', {
  visibleCalendars: (userId: string | undefined) => ({ queryKey: [userId] }),
});
```

## Mutation keys

Mutation keys that code filters on with `isMutating` are `as const` arrays in the same `keys.ts`.

```ts
/** Saves of a person's own calendar colors; a refresh waits for them to settle. */
export const CALENDAR_COLOR_MUTATION_KEY = ['calendar', 'set-calendar-color'] as const;
```

## Invalidate

- **DO** scope an invalidation to what changed, and reach every reader of it (FE-50).
- **DO** invalidate one entry with `{ queryKey, exact: true }`.
- **DO** `cancelQueries` before `invalidateQueries` when nothing may be cached yet: otherwise the invalidation joins a read already in flight, whose answer predates the change.

```ts
/** Reads a session again after the viewer's access to it changed. */
export async function readAgentSessionAgain(client: QueryClient, id: string) {
  const filters = { queryKey: agentSessionKeys.detail(id).queryKey, exact: true };
  await client.cancelQueries(filters);
  return client.invalidateQueries(filters);
}
```

Not for GraphQL documents: their cache keeps lists current itself, so read [GraphQL cache](graphql-cache.md) before refetching after a write.
