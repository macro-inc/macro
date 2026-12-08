# Walkthrough: add a query or mutation

End to end, from keys to test. Each step links to the how in [data](../data.md)
and [testing](../testing.md); rules are in
[`data.md`](../../../../.agents/rules/web/data.md).

## Steps

1. **Pick the home and the read.** Shared reads go in `src/lib/queries/<module>/`,
   feature-only ones in `src/features/<f>/queries/` (FE-01, FE-33). REST:
   TanStack Query. GraphQL: `createLiveQuery`, `createUrqlInfiniteQuery`, or
   `useSoupItemsQuery` ([where data is fetched](../data.md#where-data-is-fetched)).
2. **Keys.** Add the entry to the module's `keys.ts` with `createQueryKeys`;
   the key holds exactly the fetch inputs, plus the user id for account data
   (FE-02, FE-50; [keys](../data.md#keys-fe-02-fe-50)).
3. **Options factory.** Write a module-scope `xQueryOptions(id, …plain values)`
   with `queryFn` through `throwOnErr`, and a hook that calls it inside the
   accessor (FE-69, FE-37, FE-38; [options factories](../data.md#options-factories-fe-69-fe-38)).
   Debounced inputs feed the key and `enabled` (FE-03); data another load already
   has gets a `seedX` method (FE-04).

   From `src/features/routines/queries/schedules.ts`:

   ```ts
   // Cached past unmount; closes over the resolved schedule id only.
   function scheduleHistoryQueryOptions(scheduleId: string | null | undefined, enabled: boolean) {
     return queryOptions({
       queryKey: scheduledActionKeys.history({ scheduleId: scheduleId ?? '__none__' }).queryKey,
       enabled: enabled && Boolean(scheduleId),
       queryFn: async () =>
         throwOnErr(async () => await scheduledActionClient.listHistory({ scheduleId: scheduleId! })),
       ...QUERY_REFETCH_BEHAVIOR,
     });
   }
   export function useScheduleHistoryQuery(
     scheduleId: Accessor<string | null | undefined>,
     enabled: Accessor<boolean>
   ) {
     return useQuery(() => scheduleHistoryQueryOptions(scheduleId(), enabled()));
   }
   ```

4. **GraphQL read.** Author the operation in
   `src/lib/service-clients/service-storage/graphql/*.graphql`, run
   `bun run gen-graphql`, then read it with undefined variables to pause. From
   `src/features/saved-views/queries/saved-views.ts`:

   ```ts
   const detail = createLiveQuery(
     SavedViewDocument,
     () => {
       const id = options.id();
       return id && options.viewerId() ? { id } : undefined;
     },
     () => ({ client: client(), requestPolicy: 'cache-and-network', keepPreviousData: false })
   );
   ```

5. **Call site.** Decide the `<Suspense>` boundary for a TanStack read, or gate
   with `queryReadyGate`; render pending, error, empty, and nothing-selected
   separately, keeping cached data through refetch errors (FE-29, FE-48, FE-05;
   [call sites](../data.md#call-sites-fe-29-fe-48-fe-05)). Views wire the query
   through the feature's `context/` contract (FE-33).
6. **Mutation.** REST: module-scope mutation options with `onMutate` (cancel,
   snapshot, patch, return context), rollback in `onError` only for the last
   pending save, `scope` to keep saves in order (FE-49;
   [mutations](../data.md#mutations-and-optimistic-updates-fe-49-fe-50)).
   GraphQL: `executeOptimisticMutation` with an optimistic response, and a policy
   entry in `src/lib/queries/mutation-coverage.test.ts` (FE-58 (data);
   [GraphQL cache](../data.md#graphql-normalized-cache-fe-58-data)). Add a span in
   the `mutationFn` (`instrumentation` skill).
7. **Sync and invalidation.** Invalidate only what changed, but every reader of
   it (FE-50). With the cache live, re-read only unmaintained lists
   (`refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true, where })`); refetch
   after the last pending write settles so an earlier read can't overwrite it
   (FE-49). Pollers under open lists set `reconcile: 'id'`.
8. **Test.** Query/mutation logic in `.test.ts` with a fresh retry-off
   `QueryClient` and injected ports ([query and mutation tests](../testing.md#query-and-mutation-tests));
   cache behavior against the [GraphQL cache map](../testing.md#graphql-cache);
   UI interaction in a `tests/` browser suite (FE-81).
9. **Review.** A changed cache query, filter, limit, or its list runs the
   `cache-query-review` skill.

## Check

- Keys come from `keys.ts`; no inline arrays; key = fetch inputs.
- `just check` reports no `ts-/tsx-no-inline-query-callbacks` or
  `no-service-client-outside-queries` hits in changed files.
- The new call site's suspension lands in a boundary you chose, not
  `routes/Root.tsx`.
- An optimistic change shows at once, rolls back on failure, and survives a
  refetch that started before it; drafts and selections survive refetches.
- With the GraphQL cache on, the mutation triggers no refetch of maintained lists.
- `bun run test <path>` passes; the GraphQL mutation has a coverage policy.
