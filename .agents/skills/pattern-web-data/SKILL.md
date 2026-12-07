---
name: pattern-web-data
description: "How the web app reads and writes server data — TanStack Query modules with keys.ts over hand-written service clients and generated types, GraphQL documents read through the normalized cache with createLiveQuery, optimistic resolvers, and the on-device cache engine. Load before adding a query, mutation, service-client method, GraphQL document, optimistic update, or anything in apps/web that fetches or caches server data."
---

# Web data pattern

Two paths, both owned by query modules, never by UI components (FE-01,
ast-grep enforced):

| Data | Path | Copy |
| --- | --- | --- |
| REST endpoints | Service client method → TanStack Query module with `keys.ts` | `apps/web/src/lib/queries/channel-labels/` |
| GraphQL (Soup entities, user-scoped reads, mutations) | `.graphql` document → normalized cache → `createLiveQuery` in a query module | `apps/web/src/features/crm/queries/pipeline-entries.ts` |

The rules are [`web/data.md`](../../rules/web/data.md) (FE-01…FE-07, FE-29,
FE-48–51, FE-57–58, FE-69) and FE-38 in
[`web/libraries.md`](../../rules/web/libraries.md); the walkthroughs are
[add-http-endpoint §7](../../../docs/guides/add-http-endpoint.md#7-web-client-and-query-required-if-the-web-app-calls-it)
and [add-graphql-field §6–7](../../../docs/guides/add-graphql-field.md#6-web-documents-and-codegen).

## Role model

REST: `apps/web/src/lib/queries/channel-labels/` (a `keys.ts`, module-scope
`queryOptions` factories, mutations that update every reader). GraphQL:
`apps/web/src/features/crm/queries/pipeline-entries.ts` (documents read through
`createLiveQuery` over the normalized cache).

Don't copy: queries called from UI components, or a one-off optimistic side
list next to the cache.

## REST

- Generated types come from the service's OpenAPI
  (`bun run gen-api <service>` → `service-clients/service-<name>/generated/`).
  The app calls a hand-written method in `service-clients/service-<name>/client.ts`
  typed with those schemas: DSS through `dssFetch`, others through
  `fetchWithToken` with their `SERVER_HOSTS` entry. The orval-generated client
  functions are not used.
- A query module under `apps/web/src/lib/queries/<area>/` (or a feature's
  `queries/`) has a `keys.ts` built with `createQueryKeys`, module-scope
  `queryOptions` factories that take resolved ids (FE-69), and mutations that
  update every reader of what changed (FE-50).

## GraphQL and the normalized cache

- Documents live in `apps/web/src/lib/service-clients/service-storage/graphql/`;
  select `id` on every keyed type and `__typename` on interfaces and unions, then
  `bun run gen-graphql`.
- Reads go through `createLiveQuery`
  (`apps/web/src/lib/graphql-cache/solid/create-live-query.ts`) from a query
  module; they re-evaluate locally as the cache changes.
- Every mutation has a policy in
  `apps/web/src/lib/queries/mutation-coverage.test.ts`; predictable ones get an
  `optimisticResolver` in `apps/web/src/lib/queries/optimistic-resolvers.ts`.
  Don't predict what the server decides (ids it assigns, permissions).
- A mutation never refetches lists the cache maintains (FE-58); it returns the
  changed entity with its `id`. Optimism goes through the cache's mutation
  queue, never a one-off side list.
- The cache engine is Rust (`crates/local_cache/cache_*`, compiled to wasm for web,
  native on desktop/iOS); design notes in
  `apps/web/docs/graphql-normalized-cache-plan.md`. Live updates arrive as Soup
  realtime patches ([pattern-realtime](../pattern-realtime/SKILL.md)).

## Gotchas

- Every new query call site needs a deliberate `Suspense` boundary (FE-29); a
  read with no nearby boundary blanks unrelated UI.
- Callbacks created inside hooks and cached in query options retain components
  after unmount; build them in module-scope factories (FE-69).
- Keep cached data on screen through refetch errors (FE-48) and never wipe
  drafts on refetch (FE-49).
- Ids minted client-side must reconcile with the id an older backend returns.
- A new or changed cache query (live query, `entityFilter`, keyed read, search)
  is measured with [`cache-query-review`](../cache-query-review/SKILL.md) before
  the push.

## Test

`bun run test` (vitest) for query modules, with a fresh `QueryClient` per test
(`apps/web/docs/testing-best-practices.md`); cache behaviour per
`apps/web/docs/graphql-cache-testing.md`. `bun check` in `apps/web` type-checks
and validates the cache schemas. User-visible changes are verified in a browser
per [the app agent guide](../../../docs/agent-guide/README.md).
