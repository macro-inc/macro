# Data

Queries, keys, options factories, call sites, mutations, the GraphQL normalized
cache, and identity helpers. Details for
[`data.md`](../../../.agents/rules/web/data.md), the query call-site rules in
[`ui.md`](../../../.agents/rules/web/ui.md#query-call-sites) (FE-29, FE-48), and
FE-37/FE-38 in [`libraries.md`](../../../.agents/rules/web/libraries.md).
Step by step: [data and queries walkthrough](walkthroughs/data-and-queries.md).

## Where data is fetched

- Shared server state lives in `src/lib/queries/<module>/`, feature-only queries in
  `src/features/<f>/queries/` ([layer contract](../../../docs/architecture/frontend-features.md#queries-adapt-transport-and-own-query-mechanics)).
  Both count as "the queries package" for FE-01.
- REST reads are TanStack Query (FE-38). GraphQL documents use `createLiveQuery`
  (`@graphql-cache/solid/create-live-query`), cursor pages `createUrqlInfiniteQuery`,
  Soup lists `useSoupItemsQuery` ([choosing a reactive read](../../../docs/design/graphql-normalized-cache-plan.md#choosing-a-reactive-read)).
- Wrap every `Result` client call in `throwOnErr` (FE-37); branch on codes with
  `thrownResultErrorHasCode(error, 'FORBIDDEN')` (`src/lib/queries/agent-session/session.ts`).
- Model ids (FE-57): `FREE_DEFAULT_MODEL`, `defaultModelForPlan(hasPaidAccess)`,
  `modelsForPlan(hasPaidAccess)` from `@core/component/AI/constant`.
- A module that takes injected deps passes the client as `useQuery`'s second
  accessor: `useQuery(() => opts(deps, teamId()), () => deps.client)`
  (`src/features/crm/queries/pipelines.ts`).

## Keys (FE-02, FE-50)

From `src/lib/queries/agent-session/keys.ts`:

```ts
export const agentSessionChangesKeys = createQueryKeys('agentSessionChanges', {
  summary: (sessionId: string) => ({ queryKey: [sessionId] }),
  patch: (sessionId: string, changesetId: string) => ({
    queryKey: [sessionId, changesetId],
  }),
});
```

- `createQueryKeys` from `@lukemorales/query-key-factory`; read `.queryKey`, and
  `._def` to match a whole family (`soupKeys.search._def`).
- Account-scoped reads put the user id in the key so a persisted entry restores
  only for its owner (`calendarKeys.visibleCalendars(userId)`).
- Mutation keys that `isMutating` filters on are `as const` arrays in the same
  `keys.ts` (`CALENDAR_COLOR_MUTATION_KEY` in `src/lib/queries/calendar/keys.ts`).
- Invalidate one entry with `{ queryKey, exact: true }`. When nothing is cached
  yet, `cancelQueries` first or the invalidation joins a read that predates the
  change (`readAgentSessionAgain` in `session.ts`).

## Options factories (FE-69, FE-38)

From `src/lib/queries/agent-session/session.ts`:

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

The same hook rewritten to show the wrong pattern:

```ts
// ❌ queryFn closes over the hook's scope and the accessor; the cached query keeps both
export function useAgentSessionQuery(id: Accessor<string>) {
  return useQuery(() => ({
    queryKey: agentSessionKeys.detail(id()).queryKey,
    queryFn: () => throwOnErr(() => agentHarnessServiceClient.get(id())),
  }));
}
```

- Options outlive the view for `gcTime`, and for the whole session on a query
  another view still observes (it keeps its last observer's options).
- Naming a function or copying an id inside the hook does not isolate its
  closure; only module scope does.
- A module-scope function reference is fine inline: `queryFn: fetchSchedules`
  (`src/features/routines/queries/schedules.ts`), or
  `useQuery(connectorCatalogIconsQueryOptions)`.
- Pass plain snapshots for derived inputs (channel names, read states) as
  factory arguments; `searchSoupQueryOptions` in `src/lib/queries/soup/search.ts`
  wraps the factory call in a `createMemo` because the hook also reads its key.
- `placeholderData: keepPreviousData`, never `(previous) => previous`.
- Wrapper-hook entity filters (`meta.itemFilter`, `meta.insertFilter`, grouped
  `entityFilter`) are cached too: build them at module scope over snapshots taken
  in the accessor, as `driveItemFilter(current, viewer, context, …)` in
  `src/features/drive-view/queries/drive-data-source.ts`.
- The ast-grep rule sees functions written in options; it does not see
  references to hook-local functions or wrapper-hook arguments. Check those by hand.
- `src/lib/urql-solid` hooks are exempt: their observers are per mount.

## Inputs, seeding, filters (FE-03, FE-04, FE-06)

From `src/lib/queries/contacts/named-people.ts`:

```ts
const asked = settleMs > 0 ? debouncedDependent(names, settleMs) : names;
const query = useQuery(() => ({
  ...namedPeopleSetQueryOptions(userId() ?? '', asked()),
  enabled: !!userId() && asked().length > 0,
}));
```

- Seed through a method next to the query's options, so the key can't drift
  (`seedDocumentMetadata` in `src/lib/queries/storage/document-metadata.ts`
  calls `setQueryData(documentMetadataQueryOptions(id).queryKey, metadata)`).
- Soup/search filters spread `QUERY_FILTERS_BASE`
  (`src/features/next-soup/filters/query-filters.ts`) and add the included type:
  `filters: { ...QUERY_FILTERS_BASE, crm_company_filters: { hidden: false } }`
  (`src/features/crm/queries/company-search.ts`).

## Call sites (FE-29, FE-48, FE-05)

- Reading `query.data` on a TanStack query that has no data suspends the nearest
  `<Suspense>`. Give a component that must not blank its surroundings a
  boundary of its own (`AgentTyping` in `src/features/agent-activity/agent-typing.tsx`,
  `EmailReader` in `src/features/email-view/components/EmailReader.tsx`).
- To read without suspending, gate with `queryReadyGate` (`@queries/gate`); it
  also covers disabled, paused, and first-load-failed queries. From
  `src/lib/queries/connectors/catalog.ts`:

```ts
const entries = (): CatalogApp[] => {
  if (!queryReadyGate(query)) return [];
  return (query.data?.pages ?? []).flatMap((page) => page.apps);
};
```

- `createLiveQuery` / urql-solid / `useSoupItemsQuery` GraphQL data never
  suspends; gate on `isPending` and the data itself.
- FE-48: `<Match when={query.isPending}>` for the skeleton, then render cached
  rows with a retry row beside them on `isError`
  (`SharedMailboxesSection` in `src/features/crm/views/shared/mailbox-removal.tsx`).

## Mutations and optimistic updates (FE-49, FE-50)

From `src/lib/queries/calendar/colors.ts` (trimmed):

```ts
const calendarColorMutationOptions = {
  mutationKey: CALENDAR_COLOR_MUTATION_KEY,
  scope: { id: 'calendar-color' }, // saves reach the server in order
  mutationFn: saveCalendarColor,
  onMutate: async (change) => {
    if (answeringGraphqlCalendarHost()) return { patched: false, previous: undefined };
    const lists = visibleCalendarsOf(change.userId);
    await queryClient.cancelQueries(lists);
    const previous = /* … the calendar's color before … */;
    queryClient.setQueriesData(lists, (c) => withCustomColor(c, change.calendarId, change.color));
    return { patched: true, previous };
  },
  onError: (_e, change, snapshot) => {
    if (!snapshot?.patched || !isLastPendingSaveOf(change.calendarId)) return;
    // … restore snapshot.previous …
  },
  onSettled: (saved, _e, change, snapshot) =>
    (snapshot?.patched || saved?.transport === 'rest') &&
    isLastPendingSave(CALENDAR_COLOR_MUTATION_KEY)
      ? queryClient.invalidateQueries(visibleCalendarsOf(change.userId))
      : undefined,
};
export function useSetCalendarColorMutation() {
  return useMutation(() => calendarColorMutationOptions);
}
```

- Mutation options are module-scope too; the hook only wraps them.
- Only the last pending save of a target rolls back or refetches; an earlier
  one would overwrite the newer choice (`isLastPendingSave` in
  `src/lib/queries/calendar/setting-saves.ts`).
- Lists that poll or refetch under open pickers set `reconcile: 'id'`
  (`useSchedulesQuery` in `src/features/routines/queries/schedules.ts`).
- FE-59 ownerless mutation: export a plain function beside the hook that builds
  the same options, as `recordHistoryView` in `src/lib/queries/history/history.ts`
  (`getMutationCache().build(queryClient, upsertToHistoryMutationOptions())`).
- Put user-flow spans in the `mutationFn` (`saveCalendarColor` uses
  `Telemetry.span('calendar.set_color', …)`); see the `instrumentation` skill.

## GraphQL normalized cache (FE-58 (data))

- Optimistic GraphQL writes go through `executeOptimisticMutation(client,
  Document, variables, optimisticResponse, { uuid })`
  (`src/lib/graphql-cache/exchange/optimistic.ts`; caller
  `executeGraphqlSetCalendarColor` in `src/lib/queries/calendar/graphql/mutations.ts`).
  The exchange rolls back a rejected edit; don't add a TanStack snapshot for it.
- Every mutation document declares `resolver`, `custom:`, `authoritative:` or
  `inactive:` in `src/lib/queries/mutation-coverage.test.ts` ([adoption](../../../docs/design/graphql-normalized-cache-plan.md#adoption-and-mutation-coverage)).
- After a write, re-read only lists the cache doesn't maintain. From
  `src/lib/queries/chat.ts`:

```ts
fireAndForget(
  refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true, where: inputCanIncludeChats }),
  'chat-rename-sync'
);
const host = getGraphqlSoupCacheHost();
if (host && !host.disabled) return;
queryClient.invalidateQueries({ queryKey: historyKeys.list.queryKey }); // no cache: REST lists
```

- Engine semantics: [maintained query views](../../../docs/architecture/graphql-cache.md#maintained-query-views)
  and the [cache design](../../../docs/design/graphql-normalized-cache-plan.md).
  Run the `cache-query-review` skill when a cache query, filter, limit or its
  list changes. Cache test map: [testing](testing.md#graphql-cache).

## URL state (FE-51)

- Encode view state with `createSearchParamsCodec` (`@app/lib/split-router`) and
  test that every field round-trips (`src/features/reviews-view/reviews-tab-search.test.ts`).
- Route redirects and saved split layouts: [routing and views](routing-and-views.md).

## Identity, URLs, entities

- Show or copy a user's email with `getShownEmail(id)` / `getShownEmailFor(id, email)`
  (`@core/user`), never `macroIdToEmail` / `idToEmail`: agent teammates have
  placeholder `.invalid` addresses.
- Open links only through `openExternalUrl` (`@core/util/url`); check user-content
  URLs with `isAllowedLinkUrl` (`@macro-inc/lexical-core/utils/link-url`).
- Task projects are `initiative` / `INITIATIVE`; `project` / `PROJECT` is the
  legacy Drive folder.
- IMAP connect: [web enrollment](../../../docs/architecture/imap-engine.md#web-enrollment).
- Task properties: [property feature](../src/features/property/README.md).
