---
name: pattern-graphql
description: "How the GraphQL API is built here — graphql_<domain> adapter crates composed in complete_graph and served by document_storage_service, the normalized-cache contract on id fields, DataLoaders, replica versus primary reads, SDL regeneration, and web documents. Load before adding or changing a GraphQL type, field, query, mutation, subscription, or loader."
---

# GraphQL pattern

One schema, built with async-graphql. Every domain exposes it through its own
adapter crate, `crates/graphql/graphql_<domain>`; `crates/graphql/complete_graph` composes them;
`document_storage_service` (DSS) serves `/graphql` over HTTP and WebSocket. The
web client stores responses in a normalized cache keyed by `__typename:id`.

Follow [add-graphql-field](../../../docs/guides/add-graphql-field.md) step by
step; it lists every file. The schema contract (what `id` means, embedded
types, view-dependent values) is
[`complete_graph/AGENTS.md`](../../../crates/graphql/complete_graph/AGENTS.md).

## Role model

`crates/graphql/graphql_calendar`: user-scoped reads (`src/user_query.rs`) and
mutations with typed errors (`src/mutation.rs`, `src/writes.rs`) in a
per-domain adapter crate that only calls the domain service. For a
cross-domain field, copy `crates/graphql/graphql_crm/src/loaders.rs`. The crate has no
`AGENTS.md`: keep it exemplary, and change this skill when you change its shape.

## How we do it

- **Adapter = inbound.** Resolvers parse input, authorize with
  `require_authenticated_user` / `require_authorized_user`
  (`crates/graphql/graphql_common/src/authorization.rs`), call the domain service from a
  context struct read with `ctx.data::<…>()`, and map output. No SQL (CS-53), no
  new schema type parameters.
- **Shape.** `id: ID!` only for a global identity; everything else embedded.
  User-scoped reads hang off `user: GraphqlUser!`. Lists take `filter` and
  `limit`. Every type and field is documented (becomes the SDL description).
  Changes are additive; CI checks compatibility against shipped clients.
- **N+1.** A field resolved per list row goes through a keyed DataLoader
  (`crates/graphql/graphql_crm/src/loaders.rs`), spawned with
  `|batch| tokio::spawn(batch.in_current_span())` (ast-grep enforced).
- **Replica or primary.** Reads use the replica (1–9 s behind in production).
  Mutation replies, `soupUpdates` hydration, and read-after-write use a
  primary-backed loader (`AgentSessionEntityLoader` in
  `crates/graphql/graphql_soup/src/loaders.rs`). Local stacks can't show the lag.
- **Errors.** Typed `extensions.code`; a hidden or missing entity is `null`, not
  an error; a committed write never returns a retryable error.
- **Wiring.** Compose in `crates/graphql/complete_graph/src/schema.rs`, then insert the
  context in DSS `insert_graphql_context_data`
  (`services/document_storage_service/src/api/graphql_soup.rs`). Nothing checks
  that insert at compile time.
- **Realtime.** Subscriptions are roots on `CompleteSubscriptionRoot`, fed from
  request data (`crates/graphql/complete_graph/src/realtime.rs`); see
  [pattern-realtime](../pattern-realtime/SKILL.md).

## Copy from

| Adding | Copy |
| --- | --- |
| User-scoped reads | `crates/graphql/graphql_calendar/src/user_query.rs` |
| Mutation with typed errors | `crates/graphql/graphql_calendar/src/mutation.rs` + `src/writes.rs` |
| Cross-domain field on a Soup entity | `crates/graphql/graphql_crm/src/loaders.rs` + `SoupCrmRecordEdges` in `crates/graphql/complete_graph/src/edges.rs` |
| Subscription | `agentSessionLogAppended` in `crates/graphql/complete_graph/src/realtime.rs` |

## Web side

Documents in `apps/web/src/lib/service-clients/service-storage/graphql/*.graphql`
select `id` on every keyed type and `__typename` on interfaces and unions; `bun
run gen-graphql` regenerates types. Every mutation needs a cache policy in
`apps/web/src/lib/queries/mutation-coverage.test.ts`. See
[pattern-web-data](../pattern-web-data/SKILL.md).

## Gotchas

- Regenerate the SDL after any schema change and commit
  `static_assets/schema.graphql` (repository root):
  `SQLX_OFFLINE=true cargo run -p complete_graph --bin graphql_schema -- static_assets/schema.graphql`.
  The web bundle ships it as the cache's runtime schema.
- Data derived from another domain refreshes live only if that domain publishes
  an event `soup_realtime` maps to a patch.
- Soup entity loaders need the viewer's team
  (`soup_item_loader_with_team_access`), or team-stored entities resolve wrong.
- A new adapter crate goes in root `members`, `complete_graph` and DSS
  dependencies, then `cargo x deps`.

## Test

Execute operations through the composed schema in
`crates/graphql/complete_graph/src/schema/test/<domain>.rs` and assert SDL lines in
`crates/graphql/complete_graph/src/sdl_test.rs`; `cargo test -p complete_graph` also
fails on a stale committed SDL. Any new SQL behind a resolver goes through
[`query-review`](../query-review/SKILL.md).
