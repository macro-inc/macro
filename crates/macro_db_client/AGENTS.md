# macro_db_client

## What it is

Shared infrastructure: the MacroDB (Postgres) client. It owns every MacroDB
migration and the compile-time-checked queries for the tables listed in
`src/lib.rs`, called from most Rust services.

## Start here

- `src/lib.rs`: the module list, one module per table or feature area.
- `migrations/`: the only place MacroDB's schema changes.
- `src/item_access/get_accessible_items/`: the hottest shared access query.

## Scope

- Owns: MacroDB's schema and the `sqlx::query!` call sites in `src/`.
- Not here: domain logic, authorization and caching built on these queries.
  Many tables migrate here but are queried only by their owner (`agent_*` →
  `crates/agent_harness`, `password_*` → `crates/passwords`, `mcp_oauth_*` →
  `services/mcp_auth_proxy_service`, `import_*` → `crates/import`); check before adding
  a query here.

## Boundaries

- Depends on: `entity_access_db_utils`, `entity_registry_db_utils`,
  `models_permissions`.
- Used by: most services and many domain crates; check callers before changing
  a function's signature.

## Recipes

- Add a column or table: `sqlx migrate add --source
  crates/macro_db_client/migrations <name>` → the module in `src/<area>` →
  `nix develop --command just prepare_db` from the repo root.
- Add an owned area: `src/<area>.rs` → `pub mod <area>;` in `src/lib.rs`
  (behind a Cargo feature only if optional, like `team`).

## Checks

- `cargo test -p macro_db_client` (`SQLX_OFFLINE` unset; local MacroDB from
  `just setup_macrodb`).
- After schema or query changes: `nix develop --command just prepare_db`, and
  commit the root `.sqlx/`.

## Gotchas

- Migrations deploy before code: never drop a column or table in the PR that
  removes its last use, never edit an applied migration (add a forward fix),
  and keep new columns nullable or defaulted for older writers.
- Concurrent index builds: one statement per `-- no-transaction` migration, no
  `IF NOT EXISTS`, a short `lock_timeout` (`PGOPTIONS='-c lock_timeout=5s'`).
  If one is interrupted, check `pg_index.indisvalid` and drop only the invalid
  index before retrying.
- `entity_access`, `"Document"`, `"Chat"`, `"Project"` and `document_sub_type`
  carry `source_items` triggers: DDL locking one stalls writers to all five, so
  set a short `lock_timeout`; batch mass updates, and writers stay READ
  COMMITTED ([runbook](../../docs/runbooks/source-items.md)).
- `document_email`'s statement-level delete trigger queues every unlinked
  document for release: write a moved link before deleting the old one.
- Keep the `OFFSET 0` fence in
  `src/item_access/get_accessible_items/documents_by_id.sql`, or the planner
  scans every live document; re-measure both paths on a production-size seed before
  changing `DOCUMENT_GRANTS_LOOKED_UP_BY_ID`.
- Look grants up by id, never row by row against the caller's sources
  (`src/call_record/get/accessible_call_ids.sql`), and never join `email_links`
  per requested id (`src/user/get_user_name/names_with_email.sql`): both took
  seconds.
- Keyset pages (Trash, expired documents) order by `("deletedAt", id)`: keep
  the id tiebreak in the partial indexes and the `ORDER BY`.
- Queries using a partial index repeat its predicate literally (Spam/Trash,
  `idx_ep_crm_record_references_gin` with Soup's CRM edges); keep them in step.
- Quote and alias camelCase columns: `SELECT "userId" AS user_id`.
- `tests/coalesced_access_lookups.rs` covers the single-flight cached path; each
  test needs its own user ids.
- Password credentials and TOTP seeds live in OpenBao, never in `password_*`.
- `crm_company_deal_copies` (`crates/crm/SALES_BACKFILL.md`) cascades with the
  company and must not gain foreign keys / `ON DELETE` actions to pipelines or
  rows; drop it only with legacy company deal values in the cleanup release.

## Related

- Rules: `.agents/rules/rust/db.md`, `.agents/rules/rust/guardrails.md`
- Skills: `migration-review`, `query-writing`, `dump-schema`
- Docs: [database guide](../../docs/development/database.md),
  [MacroDB runbook](../../docs/runbooks/macrodb.md)
