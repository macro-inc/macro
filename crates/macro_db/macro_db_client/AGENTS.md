# macro_db_client

MacroDB migrations and compile-time checked queries for `src/lib.rs` tables.
Many tables migrate here but their domain owns queries; check the owner first.
Rules: [database guide](../../../docs/development/database.md), `migration-review`
and `query-writing`. Operations: [MacroDB runbook](../../../docs/runbooks/macrodb.md).

## Checks

- `cargo test -p macro_db_client` (`SQLX_OFFLINE` unset; local MacroDB from
  `just setup_macrodb`).
- `sqlx migrate add --source crates/macro_db/macro_db_client/migrations <name>`; after
  schema or query changes, `nix develop --command just prepare_db` and commit
  the root `.sqlx/`.

## Gotchas

- Dependency backfill, locking and retry rules: [properties](../../databases/properties/README.md).
- Immutable task bindings and scope queries: [README](README.md#task-catalog-bindings).
- `entity_access`, `"Document"`, `"Chat"`, `"Project"` and `document_sub_type`
  carry `source_items` triggers: DDL locking one stalls writers to all five, so
  set a short `lock_timeout`; batch mass updates, and writers stay READ
  COMMITTED ([runbook](../../../docs/runbooks/source-items.md)).
- `document_email`'s statement-level delete trigger queues every unlinked
  document for release: write a moved link before deleting the old one.
- Keep the `OFFSET 0` fence in
  `src/item_access/get_accessible_items/documents_by_id.sql`, or the planner
  scans every live document; re-measure both paths on a production-size seed
  before changing `DOCUMENT_GRANTS_LOOKED_UP_BY_ID`.
- Look grants up by id, never row by row against the caller's sources
  (`src/call_record/get/accessible_call_ids.sql`), and never join `email_links`
  per requested id (`src/user/get_user_name/names_with_email.sql`): both took
  seconds.
- Keyset pages (Trash, expired documents) order by `("deletedAt", id)`: keep
  the id tiebreak in the partial indexes. Queries using a partial index repeat
  its predicate literally (Spam/Trash, `idx_ep_crm_record_references_gin`).
- Password credentials and TOTP seeds live in OpenBao, never in `password_*`.
- `crm_company_deal_copies` and its pipeline pointer must not gain pipeline/row
  foreign keys or cascades. Retry and cleanup CALLs commit 100-company pages:
  run outside transactions. Cleanup requires complete snapshot/label matches;
  keep definitions/options and copy infrastructure for archived restores
  ([backfill](../../databases/crm/SALES_BACKFILL.md)).
- `agent_runtime_update` rows settled before migration `20261203194405` have an
  outcome but a NULL `finished_at`. `release_channel` rows are environment data
  written by operator routes (`teammates_admin channels`); no migration seeds
  them, and `resumed_at` is the last unpause.
- Stack refresh finds all source copies across repository casing via
  `idx_foreign_entity_github_lower_key`; `code_review_stack` stays nullable.
- Nullable thread snapshots use `review_threads_fetched_at` for inline cooldown
  and write fencing; no thread queue or backfill.
