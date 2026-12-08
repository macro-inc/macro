# Queries

Read when writing a TanStack query or its options, feeding it inputs, seeding its cache, or reading `query.data` in a component.

## Options factories (FE-69, FE-38)

Query options outlive the view that made them: they stay cached for `gcTime`, and for the whole session on a query another view still observes, because a query keeps its last observer's options.
A callback made inside a hook keeps that hook's accessors, owner, and detached DOM alive for as long.

- **DO** build every cached callback (`queryFn`, `select`, `refetchInterval`, pagination, placeholder, `meta` functions) in a module-scope factory over resolved ids, flags, and plain snapshots.
- **DO** call the factory inside the options accessor: `useQuery(() => itemQueryOptions(id()))`.
- **DON'T** pass accessors, props getters, or query proxies into a factory.
- **DON'T** rely on naming a function or copying an id inside the hook; only module scope isolates the closure.
- **DO** name factories `…Options`; the lint rule (`ts-/tsx-no-inline-query-callbacks`) treats only those names as factories.

```ts
// ✅ module-scope factory over a resolved id, called inside the accessor
export function agentSessionQueryOptions(id: string) {
  return queryOptions({
    queryKey: agentSessionKeys.detail(id).queryKey,
    queryFn: () => throwOnErr(() => agentHarnessServiceClient.get(id)),
    refetchInterval: (query) => { /* … reads only query.state … */ },
  });
}
export function useAgentSessionQuery(id: Accessor<string>) {
  return useQuery(() => agentSessionQueryOptions(id()));
}
```

```ts
// ❌ queryFn closes over the hook's scope and the accessor; the cached query keeps both
export function useAgentSessionQuery(id: Accessor<string>) {
  return useQuery(() => ({
    queryKey: agentSessionKeys.detail(id()).queryKey,
    queryFn: () => throwOnErr(() => agentHarnessServiceClient.get(id())),
  }));
}
```

- **DO** pass a module-scope function by reference inline: `queryFn: fetchSchedules`, or `useQuery(connectorCatalogIconsQueryOptions)`.
- **DO** use `placeholderData: keepPreviousData`, never `(previous) => previous`.
- **DO** pass derived inputs (channel names, read states) to the factory as plain snapshots; wrap the factory call in a `createMemo` when the hook also reads the key:

```ts
const queryOptions = createMemo(() =>
  searchSoupQueryOptions(
    { params: args().params, body: request() },
    channelMetadata(),
    readStates(),
    enabled()
  )
);
const query = useInfiniteQuery(queryOptions);
```

- **DO** build wrapper-hook entity filters (`meta.itemFilter`, `meta.insertFilter`, grouped `entityFilter`) the same way: they are cached too.

```ts
// module scope: closes over snapshots only (trimmed)
function driveItemFilter(current: DriveSelection, viewer: string | undefined): SoupEntityFilter {
  return (entity) => driveEntityMatchesLocation(entity, current, viewer);
}

// inside the options accessor
const current = selection();
const viewer = userId();
return { /* … */ meta: { itemFilter: driveItemFilter(current, viewer) } };
```

- **DO** check by hand what the lint can't see: it reads functions written in the options, not references to hook-local functions or wrapper-hook arguments.
- Hooks from `@app/lib/urql-solid` are exempt: their observers live per mount.

## Inputs (FE-03)

Fetch conditionally by feeding a debounced signal to the key and to `enabled`, not with a custom resource.

```ts
import { debouncedDependent } from '@core/util/debounce';

const asked = settleMs > 0 ? debouncedDependent(names, settleMs) : names;
const query = useQuery(() => ({
  ...namedPeopleSetQueryOptions(userId() ?? '', asked()),
  enabled: !!userId() && asked().length > 0,
}));
```

## Seeding (FE-04)

Pre-populate through a seeding method next to the query's options, so the key can't drift; never keep an ad hoc cache beside the query.

```ts
export function seedDocumentMetadata(metadata: DocumentMetadata) {
  queryClient.setQueryData(
    documentMetadataQueryOptions(metadata.documentId).queryKey,
    metadata
  );
}
```

## Soup and search filters (FE-06)

Spread `QUERY_FILTERS_BASE` from `@app/features/next-soup/filters/query-filters` and add the types to include.

```ts
filters: { ...QUERY_FILTERS_BASE, crm_company_filters: { hidden: false } },
```

- **DO** prefer include lists; an exclude list silently starts matching a newly added entity type.

## Call sites (FE-29, FE-05, FE-48)

Reading `query.data` on a TanStack query that has no data suspends the nearest `<Suspense>`, even when the query is disabled.

- **DO** place a deliberate `<Suspense>` boundary for each new call site; if the nearest one is the app root or the route boundary, ask which is intended.
- **DO** give a component that must not blank its surroundings (a typing indicator, a reader pane) a boundary of its own.
- **DO** read without suspending through `queryReadyGate` from `@queries/gate`; it also covers disabled, paused, and first-load-failed queries.

```ts
const entries = (): CatalogApp[] => {
  if (!queryReadyGate(query)) return [];
  return (query.data?.pages ?? []).flatMap((page) => page.apps);
};
```

- GraphQL data from `createLiveQuery`, `@app/lib/urql-solid`, or `useSoupItemsQuery` never suspends: gate on `isPending` and on the data itself.
- **DO** gate the skeleton on `isPending`, never on `isSuccess` or `isError`, and keep cached rows on screen with a retry row beside them when a refetch fails.
- **DO** handle pending, error, empty, and nothing-selected as separate states.

```tsx
<Switch>
  <Match when={props.query.isPending}>
    <Skeleton.Root label="Loading mailboxes">…</Skeleton.Root>
  </Match>
  <Match when={props.query.isError || mailboxes().length > 0}>
    <Show when={props.query.isError}>
      <RetryRow message={t('crm.sharedMailboxesLoadFailed')} query={props.query} />
    </Show>
    <Key each={mailboxes()} by="linkId">{(mailbox) => /* … */}</Key>
  </Match>
</Switch>
```
