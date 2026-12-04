# database_sql

## What it is

Part of the Databases feature: the SQL subset agents and the console use to read
and write Macro databases. A pure parse → resolve → split → engine → fold
pipeline, compiled natively and to `wasm32` (the browser's SQL editor uses the
wasm build directly).

## Start here

- `src/lib.rs`: the pipeline diagram and public re-exports; read it first.
- `src/parse.rs` → `src/resolve.rs` → `src/split.rs` → `src/engine.rs` →
  `src/fold.rs`: the stages in order; each has a sibling `test.rs`.
- `src/run.rs`: `describe_read`/`describe_select` return compiler-bound table
  and column metadata without fetching rows; `run_select` executes a resolved
  read without a write sink.
- `src/local_people.rs`: parameterized SQLite/Turso plans over an
  adapter-owned, scoped `__people` relation.
- `examples/repl.rs` (console against a live stack), `examples/gql.rs` (the
  GraphQL `split` emits); `fixtures/transcripts/*.json`: one fixture per SQL
  feature.

## Scope

- Owns: the SQL grammar, catalog binding, GraphQL-query splitting and the row
  fold, with no knowledge of Postgres, Soup or HTTP.
- Not here: table and row storage and the ops API → `crates/databases`; the
  agent-facing adapter over that service and Soup → `crates/databases_sql`.

## Boundaries

- Depends on: `filter_ast`, `item_filters`, `models_databases`.
- Used by: `crates/databases` and `crates/databases_sql` natively; the web SQL
  console through `src/wasm.rs` (crate-type `cdylib`).
- Features: `openapi` (HTTP result derives), `schema` (result JSON Schemas),
  `cli` (the type codegen binary).

## Recipes

- Add a SQL feature: `src/parse/ast.rs` + `src/parse/parser.rs` →
  `src/resolve.rs` → `src/split.rs` → `src/fold.rs` → a fixture under
  `fixtures/transcripts/`.
- Regenerate the TypeScript wire types:
  `cargo run -p database_sql --features cli --bin database_sql_types`; never
  hand-edit the output.

## Checks

- `cargo test -p database_sql`.
- `cargo check -p database_sql --target wasm32-unknown-unknown` after touching
  anything outside `src/wasm.rs`.

## Gotchas

- No native-only dependencies (`tokio`, `sqlx`); native tooling goes behind
  `cli`. Keep native transport dependencies out of the engine.
- The grammar is the contract: a statement this crate rejects must never reach
  the `databases` ops API another way.
- Reject more than 64 parenthesis levels before parsing, and keep pushed
  AND/OR/IN filters balanced so long statements serialize and drop safely.
- Browser routing uses `describe_read` metadata (`describeRead`/`describeView`
  in the wasm shell), never SQL-text matching.
- Built-in table and column IDs are UUID-shaped constants, not RFC-versioned
  UUIDs: validate them as strings.
- `local_people` plans run filters, grouping and limits in storage, fail on
  unsupported joins instead of enumerating contacts, and cap output at 500 rows
  and 64 columns (adapters enforce the 512 KiB scalar budget).
- People identity hints are emitted only for equality on the built-in
  `people.id` column; other people reads stay unhinted so bounded adapters
  refuse explicitly. Ordinary tables named people keep ordinary hints.
- Preserve `Catalog.scope` through the browser wire boundary; it gives the
  selected database precedence for unqualified table names.

## Related

- Skill: `database-core` · Rules: `.agents/rules/rust/architecture.md`
