# account_manager_scope

## What it is

What an account manager's grant lets it reach: the seven scopes a person
grants (`AccountManagerScope`, stored by `snake_case` name), a `ScopeSet` of
them, and `requirement(method, path)`, the route catalog that says which
scope each SDK request needs. No I/O, so `macro_authorization`,
`account_manager_core` and entity access can all read it.

## Start here

- `src/lib.rs`: scopes, `ScopeSet`, `Requirement`, `requirement()`.
- `src/catalog.rs`: every SDK operation's requirement, keyed by the SDK's
  method and path. A request matching nothing is `Never`.

## Boundaries

- Depends on: `agent_attribution` (its path normalizer, `path_forms`).
- Used by: `macro_authorization` (refuses a manager credential outside its
  scopes), `account_manager_*` (stores them on the grant), `entity_access`
  (per-entity checks).

## Checks

- `just rust-test -p account_manager_scope`
- `just rust-test -p agent_harness_service -- account_manager` holds the catalog
  to the SDK's operation catalog both ways.

## Gotchas

- Classify every new SDK operation in `catalog.rs`, or the harness test
  fails. When unsure, `NEVER`: managers are refused by default.
- Parsing stored names drops ones this build doesn't know, so a rollback
  never widens a grant. Wire input is strict (400 on an unknown name).
- Routes shared across entity types (`/documents/{id}`, `/entities/...`)
  need any of the scopes they can serve here; the entity extractor then
  checks the scope for the actual entity.
