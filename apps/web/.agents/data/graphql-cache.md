# GraphQL cache

Read when writing a GraphQL mutation, an optimistic GraphQL write, or the refresh after a write while the normalized cache may be answering reads.

## How the cache keeps lists current

The normalized cache stores entities by `__typename` and `id`, and keeps each live query's view maintained: a record change re-renders only the rows that select it, and a changed row is re-checked against the list's filter.
An optimistic write and the records a mutation returns update every maintained list that reads them.

- **DON'T** refetch a list the cache maintains after a mutation (FE-58 (data)): the refetch reads a lagging replica and puts stale state back.
- **DO** read again only lists the cache can't keep current, everything when the cache is off, or as a fallback after a failure.
- **DO** write the confirmed rest of a partly answered write into the cache yourself.
- **DO** select `id` and a concrete `__typename` on every entity; without them the cache replaces the whole result instead of reusing entities.

## Optimistic writes

Send an optimistic GraphQL write through `executeOptimisticMutation` from `@graphql-cache/index`.
The exchange rolls back a rejected edit, so don't add a TanStack snapshot or `onMutate` for it.

```ts
const result = await executeOptimisticMutation(
  client,
  SetCalendarColorDocument,
  { input: { calendarId: args.calendarId, color: args.color } },
  {
    setCalendarColor: {
      __typename: CALENDAR_TYPENAME,
      id: args.calendarId,
      customColor: args.color,
    },
  } as OptimisticResponse<SetCalendarColorMutation>,
  { uuid: uuidv5(args.calendarId, CALENDAR_COLOR_NAMESPACE) }
).toPromise();
const disposition = optimisticMutationDispositionOf(result);
if (disposition?.kind === 'queued') return { kind: 'queued' };
if (result.error) throw graphqlError(result);
// The queue can give up on a write that brought back no error.
if (disposition?.kind === 'permanently-failed') throw disposition.error;
return { kind: 'committed' };
```

- **DO** reuse a `uuid` (a `uuidv5` of the target) only when a newer intent safely replaces a queued older one, as a newer color replaces a queued color; otherwise let each write get a fresh one.
- **DO** handle all three outcomes: queued, failed, committed.

## Declare every mutation's policy

Every GraphQL mutation document declares how it updates the cache in the `policies` map of `src/lib/queries/mutation-coverage.test.ts`, or the test fails.

```ts
const policies = {
  RenameEntities: 'resolver',
  SetFavorite: 'custom: favorite list membership',
  UpdateSavedView: 'authoritative: revision and sharing need server confirmation',
  // …
};
```

- `resolver`: a registered optimistic resolver predicts the result.
- `custom: <why>`: the caller writes its own optimistic records.
- `authoritative: <why>`: the server owns the outcome, so the write revalidates instead.
- `inactive: <why>`: the UI doesn't send this document (for example, it uses another one).
- **DON'T** satisfy the gate with an empty optimistic response; an exception names a real server-owned outcome.

## Refresh after a write

Refresh only the active Soup queries the cache doesn't maintain, and fall back to TanStack invalidation only when the cache is off.

```ts
import { fireAndForget } from '@core/util/fireAndForget';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';

fireAndForget(
  refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true, where: inputCanIncludeChats }),
  'chat-rename-sync'
);
const host = getGraphqlSoupCacheHost();
if (host && !host.disabled) return;
queryClient.invalidateQueries({ queryKey: historyKeys.list.queryKey }); // no cache: REST lists
```

Without the cache, a committed GraphQL mutation already reads every mounted GraphQL query again before it settles, so the caller adds nothing for those.

## Review cost

Run the `cache-query-review` skill when a change adds or changes a cache query, its filter, limit, or sort, or the list that renders it.

Not for testing the cache: read [GraphQL cache tests](../testing/graphql-cache.md).
