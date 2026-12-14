# database_sql_engine

The SQL subset agents and the console use on Macro databases: a pure parse →
resolve → split → engine → fold pipeline (diagram in `src/lib.rs`), native and
`wasm32` (the browser SQL editor uses it directly). Storage and the ops API →
`crates/databases`; the agent adapter → `crates/databases/database_sql/database_sql_runner`.

## Recipes

- Add a SQL feature: `src/parse/` → `resolve.rs` → `split.rs` → `fold.rs` → a
  fixture under `fixtures/transcripts/`.
- Regenerate TypeScript wire types:
  `cargo run -p database_sql --features cli --bin database_sql_types`; never
  hand-edit the output.

## Checks

- `just rust-test -p database_sql`.
- `just rust-check -p database_sql --target wasm32-unknown-unknown` after touching
  anything outside `src/wasm.rs`.

## Gotchas

- No native-only dependencies (`tokio`, `sqlx`); native tooling goes behind
  `cli`.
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
