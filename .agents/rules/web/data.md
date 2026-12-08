---
description: "Queries, caching, and where data is fetched."
paths:
  - "apps/web/src/lib/queries/**"
  - "apps/web/src/features/**/queries/**"
  - "apps/web/src/lib/graphql-cache/**"
  - "apps/web/src/lib/service-clients/**"
globs: "apps/web/src/lib/queries/**,apps/web/src/features/**/queries/**,apps/web/src/lib/graphql-cache/**,apps/web/src/lib/service-clients/**"
alwaysApply: false
---

# Frontend data fetching

Queries, caching, and where data is fetched. Query call sites in views (FE-29, FE-48)
are in [`ui.md`](ui.md#query-call-sites); callback lifetimes in detail are in the
[reference](../../../apps/web/docs/reactivity-and-data-reference.md#query-callback-lifetimes).

- **FE-01** Never call a service client outside the `queries` package: UI calling an
  endpoint usually re-fetches what a query already caches (ast-grep
  `ts-/tsx-no-service-client-outside-queries`, warning).
- **FE-02** Every query module has a `keys.ts` structured like the existing ones.
- **FE-03** Conditional fetching passes a debounced signal to `enabled`, not a custom
  resource.
- **FE-04** Pre-populate through a cache-seeding method on the query, not an ad hoc
  cache.
- **FE-05** Data-dependent UI that must not suspend uses `queryReadyGate`.
- **FE-06** Extend `QUERY_FILTERS_BASE`, and prefer explicit include lists: exclude
  lists silently break when an entity type is added.
- **FE-07** Never hardcode backend-owned config (system bot config): fetch it or
  generate its types from the backend.
- **FE-57** Never hardcode a `provider/model` id: pick from `@core/component/AI/constant`
  by plan (`FREE_DEFAULT_MODEL`, `defaultModelForPlan`, `modelsForPlan`); the backend
  403s models outside the plan (ast-grep `ts-/tsx-no-hardcoded-model-id`, error).
- **FE-69** Query options outlive their UI, and a callback made in a hook can retain
  accessors, owners, and detached DOM. Build every cached callback (`queryFn`,
  `select`, `refetchInterval`, pagination, placeholder, `meta` functions) and wrapper
  entity filter in a module-scope factory over resolved IDs, flags, and plain
  snapshots, called inside the options accessor (`useQuery(() => itemQueryOptions(id()))`);
  never pass accessors, props getters, or query proxies. Use `keepPreviousData`, not
  `placeholderData: (p) => p`. `src/lib/urql-solid` hooks are exempt (ast-grep
  `ts-/tsx-no-inline-query-callbacks`, CI error). Examples:
  [drive-data-source](../../../apps/web/src/features/drive-view/queries/drive-data-source.ts),
  [session](../../../apps/web/src/lib/queries/agent-session/session.ts),
  [search](../../../apps/web/src/lib/queries/soup/search.ts).
- **FE-49** Refetches and optimistic updates never wipe local state (drafts, anchors,
  selections), and a refetch started before a mutation can't overwrite its result.
  Rollback state lives in `onMutate`; temporary ids are never openable. A query that
  polls or refetches under open lists and pickers sets `reconcile: 'id'`.
- **FE-50** Scope invalidation to what changed, but update every reader of it. Query
  keys hold exactly the fetch inputs.
- **FE-58** With the GraphQL normalized cache, a mutation never refetches the lists the
  cache maintains: its optimistic write and returned records update them, and a refetch
  reads a lagging replica that puts stale state back. Read again only lists the cache
  can't keep current (`unmaintainedOnly`), everything without the cache, or as a failure
  fallback. A partly answered write puts the confirmed rest into the cache itself.
- **FE-51** URL state round-trips every field; removed or renamed routes and route ids
  get redirects, and saved split layouts keep working.
- **FE-82** Hold a parked desktop tab's work at render leaves (`pane-activity.ts`), never
  in stores or session state; a view's own query may pause fetching or defer evaluating
  (`usePaneLive`); marks, view records, presence read `usePaneShown`.
