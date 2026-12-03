# favorites

## What it is

Backs favoriting/pinning across Macro surfaces (sidebar, Home/Soup):
user- and team-scoped ordered collections of entities, following the
hexagonal architecture pattern.

## Start here

- `core/src/service.rs` + `core/src/mutation_service.rs`: the service and
  its mutation (reorder/add/remove) logic.
- `core/src/ports.rs`: the repository port, implemented in `outbound`.
- `inbound/src/axum_router.rs`, `inbound/src/toolset.rs`: HTTP router and AI
  toolset adapter.
- `outbound/src/pg_favorites_repo.rs`: the Postgres adapter.

## Scope

- Owns: favoriting/ordering for any entity type, behind `ports`, `inbound`,
  `outbound`, `ai_tools` feature flags.
- Not here: the GraphQL favorites surface → `crates/graphql/graphql_favorite`.

## Boundaries

- Depends on: `entity_access` (ports), `macro_authorization` (inbound),
  `entity_kind`, `cowlike`.
- Used by: `graphql_favorite`, `agent_tools`, `complete_graph`, `soup`,
  `document_storage_service`, `authentication_service`.

## Recipes

- Add a favoritable entity type: `validate_favoritable` in
  `core/src/mutation_service.rs` → `list_favorites` in
  `outbound/src/pg_favorites_repo.rs` if the kind can be deleted → caller's
  feature wiring.
- Add an AI tool action: `inbound/src/toolset.rs` → `core/src/mutation_service.rs`.

## Tool contracts

- The AI adapter omits legacy chat targets; only advertise entity types supported by the domain mutation service.
- `ExternalChat` entities are favoritable through the generic entity reference.

## Checks

- `cargo test -p favorites_core -p favorites_inbound -p favorites_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- `outbound/merge::retarget_favorites_in` points favorites of merged CRM
  records at the record that stays, one per user, in the caller's
  transaction.
- Authorize adds with `ports::FavoriteView`, not `ViewAccessLevel`: channels
  resolve to channel roles, which `ViewAccessLevel` never accepts.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
