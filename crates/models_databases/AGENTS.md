# models_databases

The typed write vocabulary of Macro Databases: ops, cell/column/view types, the
cast rule, view evaluation and fractional-index position keys, shared by the SQL
engine (also in the browser via wasm), the HTTP API and the domain.

- Stay wasm-safe: no `workspace-hack` (see `.config/hakari.toml`), and only
  wasm-compatible dependencies.
- Add a column kind: `src/ops.rs` (`ColumnKind`, `CellValue`) → `src/cast.rs`
  → `src/views/eval.rs` if it affects filtering or sorting → consumers in
  `database_sql`/`databases_sql`.
- Percentage is Number storage shown as a percent (0.25 displays as 25%), not a
  new cell value. Number↔Percentage is format-only and does not rescale.
