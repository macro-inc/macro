# databases_sql

Runs the `database_sql` engine over live Macro databases for agents
(`QueryDatabase`, `SaveDatabaseQuery`) and HTTP (`POST /databases/query`,
`POST /databases/queries`). Reads go through Soup and contacts
(`src/row_source.rs`), writes through `databases`' typed ops
(`src/ops_sink.rs`). The grammar is `crates/database_sql`; storage and
`GET /databases/queries/{id}` stay in `crates/databases`.

## Checks

- `cargo test -p databases_sql --features ai_tools,inbound`.

## Gotchas

- Depend only on the domain crates' `ports` features; never import
  `databases`' or `soup`'s `outbound` adapters. The composition root supplies
  them.
- Saving compiles the question, so the save route lives here, not in
  `crates/databases`.
- HTTP SQL reads use the viewer catalog; writes mint edit receipts and forward
  version guards into atomic ops. Never retry a statement automatically.
- The `.md` files in `src/toolset/` are the tool descriptions sent to the
  model; `sql_guide.md` is shared by both tools.
