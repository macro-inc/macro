# complete_graph

## What it is

Composes the domain GraphQL adapter crates (`graphql_soup`,
`graphql_properties`, `graphql_notification`, `graphql_email`,
`graphql_entity_mutation`, `graphql_team_agent_mail`, `graphql_passwords`, and others, on `graphql_common`) into the one
GraphQL schema the web client's normalized cache reads. The cache build
checks shapes, not semantics: the conventions below are what schema review
must check.

## Start here

- `src/schema.rs`: the composed schema, `build_schema` and `soupUpdates`.
- `src/edges.rs`: `SoupEdges`, the cross-domain Soup resolvers.
- `src/realtime.rs`: agent-session log and activity subscriptions.
- `src/mail_cache_profile.rs`: Mail capsule negotiation.
- `src/sdl_test.rs`: SDL contract tests.
- [Add a GraphQL field](../../docs/guides/add-graphql-field.md): the
  end-to-end walkthrough.

## Recipes

- Regenerate the SDL after any schema change, from the repo root:
  `cargo run -p complete_graph --bin graphql_schema -- static_assets/schema.graphql`,
  then `bun gen-graphql` in `apps/web`.

## Checks

- `cargo test -p complete_graph`
- `cargo x graphql-schema-compat` (CI runs it against `origin/main`).

## Gotchas

- Clients key records by `__typename:id`, so `id: ID!` means global
  identity: two responses with the same pair merge into one record. Name
  references to other things' ids descriptively (`propertyDefinitionId`).
- Types without `id` are embedded values. Never give them a constant or
  synthetic id (it would merge every instance), and never put entity facts on
  them; per-view values go in an embedded field keyed by an argument
  (`GraphqlSoupEmailThread.pagePreview(page:)`).
- `id` must be exactly `ID!` and the query root has none;
  `crates/client/cache-schema/src/lib.rs` refuses the schema otherwise.
  Renaming or removing an `id` rotates cache keys: call it out in review.
- `GraphqlUser.id` is the authenticated user from the request context, never
  anything else: the client wipes its cache when it changes. Put new
  user-scoped data under `GraphqlUser`, not on the root.
- A field every Soup entity type implements belongs on the
  `GraphqlSoupEntity` interface and its SDL test; `content` stays on concrete
  types. Crate ownership never leaks into the interface.
- `SoupUpdated.item` is non-null: build patches with
  `SoupPatch::hydrate_updated` or `SoupPatch::deleted`, poll hydrations
  concurrently for DataLoader batching, and never infer a deletion from a
  missing item. A mutation keeps its committed outcome when its effects fail
  and reports the error at the `effects` path.
- Never remove or narrow what deployed clients send without a dated
  deprecation (`Remove after YYYY-MM-DD`, at least 30 days out).
- Additive changes keep persisted caches; a change that makes stored records
  unsafe bumps `CACHE_SCHEMA_COMPATIBILITY_EPOCH`
  (`crates/client/cache-schema/src/lib.rs`).
- Mail capsules: absent or unknown capabilities get v2; only explicit
  `soup-mail-v5` gets current ones. Never infer support from a version.
- Agent-session activity subscriptions check session view access and recheck
  current entity access before emitting CRM activity.
- `GraphqlContact.id` is the viewer/person pair, not the target user; an empty
  contacts search page with a continuation is not exhausted (only null is).
- `directMessageChannelId` never creates a DM; DSS HTTP and websocket requests
  insert the contexts these viewer reads need.

- `GraphqlUser.passwordVault(id)` and vault mutations (`graphql_passwords`) are
  metadata only: `src/sdl_test/passwords.rs` pins exact field allowlists and
  rejects secret-like names on `Password*` types.

## Related

- `apps/web/docs/graphql-normalized-cache-plan.md`,
  `crates/client/cache-core/AGENTS.md`
