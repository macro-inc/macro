# complete_graph

Composes the domain GraphQL adapter crates into the one schema the web
client's normalized cache reads. The cache build checks shapes, not semantics:
the conventions below are what schema review must check. Walkthrough:
[Add a GraphQL field](../../../docs/guides/add-graphql-field.md).

## Checks

- After any schema change, from the repo root:
  `cargo run -p complete_graph --bin graphql_schema -- static_assets/schema.graphql`,
  then `bun gen-graphql` in `apps/web`.
- `cargo test -p complete_graph`; `cargo x graphql-schema-compat` (CI runs it
  against `origin/main`).

## Gotchas

- Keep `addIds`/`removeIds` alongside legacy `value`; compose non-recursive `GraphqlTaskDependencyState` with canonical task IDs through the properties helper.
- Clients key records by `__typename:id`, so `id: ID!` is global identity: two
  responses with the same pair merge. Name references to other things' ids
  descriptively (`propertyDefinitionId`).
- Types without `id` are embedded values: never give them a constant or
  synthetic id, or entity facts; per-view values go in a field keyed by an
  argument (`GraphqlSoupEmailThread.pagePreview(page:)`).
- `id` must be exactly `ID!` and the query root has none (`cache-schema`
  refuses otherwise). Renaming or removing an `id` rotates cache keys.
- `GraphqlUser.id` is only the authenticated user: the client wipes its cache
  when it changes. Put new user-scoped data under `GraphqlUser`.
- A field every Soup entity type implements belongs on `GraphqlSoupEntity` and
  its SDL test; `content` stays on concrete types.
- `SoupUpdated.item` is non-null: build patches with
  `SoupPatch::hydrate_updated` or `SoupPatch::deleted`, poll hydrations
  concurrently for DataLoader batching, never infer deletion from a missing
  item. A mutation keeps its committed outcome when effects fail and reports
  the error at the `effects` path.
- Never remove or narrow what deployed clients send without a dated
  deprecation (`Remove after YYYY-MM-DD`, at least 30 days out).
- A change that makes stored records unsafe bumps
  `CACHE_SCHEMA_COMPATIBILITY_EPOCH`; additive changes keep persisted caches.
- Mail capsules: absent or unknown capabilities get v2; only explicit
  `soup-mail-v5` gets current ones. Never infer support from a version.
- Agent-session activity subscriptions recheck entity and property-definition
  access before emitting, using the request's `ActivityPropertyVisibility` port.
- `GraphqlContact.id` is the viewer/person pair; an empty contacts page with a
  continuation is not exhausted (only null is).
- `directMessageChannelId` never creates a DM.
- Password vault fields are metadata only: `src/sdl_test/passwords.rs` pins
  allowlists and rejects secret-like names on `Password*` types.
- Channel messages flatten `graphql_channel` onto `GraphqlUser` via `ChannelGraphqlContext`; `channelTimelineUpdates` streams DSS fan-out ([docs](../../../docs/architecture/channel-timeline-updates.md)). `schema/test/channel_messages*` covers reads, replay, the four mutations, the session gate.

`apps/web/docs/graphql-normalized-cache-plan.md`, `crates/client/cache-core/AGENTS.md`
