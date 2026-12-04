# database_sql_runner

## What it is

Part of the Databases feature: runs the `database_sql_engine` engine over Macro
databases for agents and authenticated HTTP clients, alongside the browser's direct
`database_sql_engine` wasm usage. Reads go through Soup and contacts, writes go
through `databases`' typed ops.

## Start here

- `inbound/src/axum_router.rs`: `POST /databases/query`, delegating to the same SQL service.
- `core/src/lib.rs`: module list and public re-exports (`DatabasesSql`, `SqlRequest`,
  `SqlOutcome`).
- `core/src/service.rs`: the entry point — runs a parsed statement's engine
  `Request`s against `row_source`/`ops_sink` and returns a `SqlOutcome`.
- `core/src/row_source.rs` / `core/src/ops_sink.rs`: the two adapters that plug this
  crate's Soup/contacts/databases access into the `database_sql_engine` engine's
  generic `RowSource`/write traits.
- `inbound/src/toolset.rs` + `inbound/src/toolset/*.md`: the `QueryDatabase` and
  `SaveDatabaseQuery` agent tools; the `.md` files are the tool descriptions
  sent to the model.
- `core/src/view_only.rs`: a read-only variant of access, used where writes must be
  refused.

## Scope

- Owns: binding the `database_sql_engine` engine to live Macro data for agents, the HTTP
  query and saved-question routes (`POST /databases/query`, `POST /databases/queries`),
  and the two SQL agent tools. Saving compiles the question here, so its route
  lives here rather than in `crates/databases/databases`, which keeps `GET
  /databases/queries/{id}`.
- Not here: the SQL grammar/engine itself → `crates/databases/database_sql_engine`; table/row
  persistence and the ops API → `crates/databases/databases`.

## Boundaries

- Depends on: `database_sql_engine` (engine), `databases` (ops/storage, `ports` only),
  `soup`, `contacts`, `entity_access` (all `ports`-only — this crate is an
  adapter, not a composition root).
- Used by: `crates/ai/agent_tools` (wires the `ai_tools` feature's `QueryDatabase`/
  `SaveDatabaseQuery` into the agent toolset), and DSS (HTTP query composition).

## Recipes

- Change what a SQL read/write can see or do: `core/src/row_source.rs` or
  `core/src/ops_sink.rs` → `core/src/service.rs`.
- Edit a tool's behavior or its description: `inbound/src/toolset/query_database.rs` /
  `query_database_writes.md` or `inbound/src/toolset/save_database_query.rs` →
  `inbound/src/toolset/sql_guide.md` if the shared SQL guidance text changes.

## Checks

- `cargo test -p database_sql_runner_core -p database_sql_runner_inbound --all-features`.

## Gotchas

- This crate only depends on `ports` features of its domain crates — it must
  not import `databases`' or `soup`'s `outbound` adapters directly; the
  composition root supplies those.

- HTTP SQL reads use the viewer catalog; writes mint edit receipts and forward
  version guards into atomic ops. Never retry a statement automatically.

## Related

- Skill: `database-core` · Rules: `.agents/rules/rust/architecture.md`
