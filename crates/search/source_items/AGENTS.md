# source_items

Backfill, audit and tests for the `source_items` listing projection: one row
per (source, document/chat/project), read newest first by `crates/search/soup/soup`.
Triggers on `entity_access`, `"Document"`, `"Chat"`, `"Project"` and
`document_sub_type` keep it current for every writer, including cascades and
replica-mode loads; the inputs stay authoritative. The functions live in
`crates/macro_db/macro_db_client/migrations/*_source_items.sql` (see its header).
Rollout and recovery: `crates/search/soup/soup/SOURCE_ITEMS_ROLLOUT.md` and
`docs/runbooks/source-items.md`.

## Gotchas

- Reads trust the table only per `source_items_control` /
  `source_items_exact()`: `source_items_install_triggers()` records when
  maintenance came on, `source_items_remove_triggers()` disables it and clears
  that, and only a backfill run wholly under maintenance marks it backfilled.
- Writes to the inputs must run under READ COMMITTED; the triggers raise
  `25000` otherwise, because an older snapshot could miss a concurrent change.
- Never write `source_items` outside the triggers and the backfill: a hand
  edit is drift that only the backfill repairs.
- Schema-qualify every permanent object in the trigger functions; they run at
  COMMIT under whatever `search_path` the writer set.
- The rewrite functions take id arrays whose size their plans can't see. Reach
  grants and items only through index probes (one-id lateral calls,
  `source_items_wanted`, grants on the uuid column), never by joining an
  unindexed set, or a bulk change goes quadratic;
  `bulk_grant_changes_commit_in_linear_time` catches it.
- Writers can't use `PREPARE TRANSACTION` (the change record is a temporary
  table), and `SET CONSTRAINTS ALL IMMEDIATE` rewrites rows per statement,
  holding buckets for the rest of the transaction.
- Changing what a row holds is a new migration, then `src/audit.sql` to
  match, then `src/test.rs` and the fuzz's write mix. Tests that write inputs
  load `fixtures/triggers.sql` first.

## CLI

`source_items` (`--features cli`) requires `--env <dev|prod>` before `audit` or
`backfill`, resolves primary MacroDB from account-scoped Secrets Manager
(`macro-db-{dev|prod}`) with RDS hostname + `VerifyFull` TLS verification, and
refuses ambient `DATABASE_URL`, `PG*`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*`, and
`LOG_SENSITIVE_BODIES`. `audit` and default `backfill` run read-only; mutating
`backfill --execute` requires confirmation (`y` dev, `prod backfill` prod) or
`--yes`. Results (`--json`) go to stdout, diagnostics to stderr; exit codes: 0/1/2/3.

## Checks

- `cargo test -p source_items --features cli --bin source_items --test entrypoint`
- `cargo test -p source_items` (`SQLX_OFFLINE` unset; local MacroDB).
