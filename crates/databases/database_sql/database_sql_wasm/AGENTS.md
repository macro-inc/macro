# database_sql_wasm

## What it is

The browser build of `database_sql_engine` (the database SQL engine the web app runs in the browser). It holds only the `cdylib`
that wasm-pack builds; the code and its wasm-bindgen exports live in
[`database_sql_engine`](../database_sql_engine/AGENTS.md). Keeping the cdylib here means native
builds of `database_sql_engine` link no shared library, and builds of different
services no longer overwrite each other's uplifted `libdatabase_sql.so`.

Wasm-pack generates the npm package as `database_sql`. The wrapper stays in
`database_sql_wasm/`.

## Checks

- `just build-database-sql-wasm` in `apps/web` (wasm-pack, `--out-name database_sql`).
