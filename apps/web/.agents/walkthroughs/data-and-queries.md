# Add a query or mutation

Read when adding or changing a query, mutation, cache read, or sync path, from keys to tests.

## 1. Pick the home and the read

- Put shared reads in `src/lib/queries/<module>/` and feature-only reads in `src/features/<name>/queries/` (FE-01, FE-33).
- Read REST with TanStack Query, and GraphQL with `createLiveQuery`, `createUrqlInfiniteQuery`, or `useSoupItemsQuery`: [data](../data/overview.md).

## 2. Add the key

- Add the entry to the module's `keys.ts` with `createQueryKeys`, never an inline array.
- Make the key hold exactly the fetch inputs, plus the user id for account data (FE-02, FE-50): [query keys](../data/query-keys.md).

## 3. Write the options factory

- Write a module-scope `xQueryOptions(id, …plain values)` whose `queryFn` crosses with `throwOnErr`, and a hook that calls it inside the accessor (FE-69, FE-37, FE-38): [queries](../data/queries.md).
- Feed debounced inputs into the key and `enabled` (FE-03), and give data another load already has a `seedX` method (FE-04): [queries](../data/queries.md).
- Results and `throwOnErr` in detail: [results and errors](../architecture/results-and-errors.md).

## 4. Write a GraphQL read

- Author the operation in `src/lib/service-clients/service-storage/graphql/*.graphql` and run `bun run gen-graphql`.
- Read it with `createLiveQuery`, returning `undefined` variables to pause it until its inputs exist: [GraphQL cache](../data/graphql-cache.md).

```ts
const detail = createLiveQuery(
  SavedViewDocument,
  () => {
    const id = options.id();
    return id && options.viewerId() ? { id } : undefined; // undefined pauses the query
  },
  () => ({ client: client(), requestPolicy: 'cache-and-network', keepPreviousData: false })
);
```

## 5. Wire the call site

- Choose the `<Suspense>` boundary for a TanStack read, or gate it with `queryReadyGate` (FE-29): [queries](../data/queries.md).
- Render pending, error, empty, and nothing-selected separately, and keep cached data through a refetch error (FE-48, FE-05).
- In a layered feature, views reach the query through the feature's `context/` contract (FE-33): [architecture](../architecture/overview.md).

## 6. Write the mutation

- REST: write module-scope mutation options with `onMutate` that cancels, snapshots, patches, and returns context; roll back in `onError` only for the last pending save; set `scope` to keep saves in order (FE-49): [optimistic updates](../data/optimistic-updates.md).
- GraphQL: call `executeOptimisticMutation` with an optimistic response and add the document's policy to `src/lib/queries/mutation-coverage.test.ts` (FE-58 (data)): [GraphQL cache](../data/graphql-cache.md).
- Add a span in the `mutationFn` (`instrumentation` skill).

## 7. Sync and invalidate

- Invalidate only what changed, but every reader of it (FE-50): [query keys](../data/query-keys.md).
- With the GraphQL cache live, re-read only lists it doesn't maintain with `refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true, where })`: [GraphQL cache](../data/graphql-cache.md).
- Refetch after the last pending write settles, so an earlier read can't overwrite it (FE-49): [optimistic updates](../data/optimistic-updates.md).
- Set `reconcile: 'id'` on pollers that feed open lists.

## 8. Test

- Test query and mutation logic in a `.test.ts` with a fresh retry-off `QueryClient` and injected ports: [query tests](../testing/query-tests.md).
- Test cache behavior where the cache test map says: [GraphQL cache tests](../testing/graphql-cache.md).
- Test UI interaction in a browser suite CI runs (FE-81): [browser suites](../testing/browser-suites.md).

## 9. Review

- Run the `cache-query-review` skill when a cache query, its filter or limit, or the list that renders it changed.

## Check

- [ ] Keys come from `keys.ts`; no inline arrays; key equals the fetch inputs.
- [ ] `just check` reports no `ts-/tsx-no-inline-query-callbacks` or `no-service-client-outside-queries` hits in changed files.
- [ ] The new call site suspends into a boundary you chose, not the app root.
- [ ] An optimistic change shows at once, rolls back on failure, and survives a refetch that started before it; drafts and selections survive refetches.
- [ ] With the GraphQL cache on, the mutation triggers no refetch of maintained lists.
- [ ] `bun run test <path>` passes; the GraphQL mutation has a coverage policy.
