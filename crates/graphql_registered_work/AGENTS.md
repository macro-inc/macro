# graphql_registered_work

## What it is

Inert GraphQL stubs left by the removed registered work feature (sessions an
account registered as its work). `registeredWork` under the viewer (resolved in
`complete_graph`) is always empty, and the `registeredWorkUpdates` subscription
never sends. They stay only so documents from clients built before the removal
still validate. Not Home's work feed (`graphql_work_feed`).

## Start here

- `src/objects.rs`: `GraphqlRegisteredWork` and the patch union, uninhabited.
- `src/subscriptions.rs`: `RegisteredWorkSubscriptionRoot`, a pending stream.

## Scope

- Owns: the deprecated schema surface only. Nothing backs it.

## Boundaries

- Depends on: `graphql_soup`, `graphql_common`.
- Used by: `complete_graph` (schema composition).

## Recipes

- Remove after 2027-01-05: delete this crate, the `registeredWork` field and
  the subscription root in `complete_graph`, regenerate
  `static_assets/schema.graphql`, and run `cargo x graphql-schema-compat`.

## Checks

- `cargo test -p complete_graph` (`SQLX_OFFLINE` unset).

## Related

- `docs/guides/add-graphql-field.md` step 8 (dated removals).
