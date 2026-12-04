# email_db_client

## What it is

Email: SQLx access to MacroDB's email tables (messages, threads, contacts,
labels, links, attachments, sync tokens, CRM cleanup, backfill), plus legacy
ingestion and workflow helpers not yet moved into `crates/email`.

## Start here

- `src/lib.rs`: one module per table or feature area.
- `src/messages/insert.rs`: message ingestion (`insert_message_with_tx`).
- `src/threads/update.rs`: thread metadata and attachment flags.
- `src/labels/pending_writes.rs`: staged Gmail label writes.
- `src/parse/`: service↔DB conversion and column limits.
- `README.md`: local test database setup.

## Scope

- Owns: email-table statements, relational predicates and
  transaction-scoped storage operations.
- Not here: workflow policy → `crates/email`; provider protocols →
  `email_api_client`; migrations → `crates/macro_db_client/migrations/`.
- Check [remaining boundaries](../../docs/architecture/email-backend.md#remaining-boundaries-to-review)
  before treating a helper as a statement-only port.

## Boundaries

- Depends on: `models_email`, `models_pagination`, `email_utils`.
- Used by: `crates/email`, `crates/search_service`, calendar_service,
  authentication_service, search_processing_service, email_service.

## Recipes

- Add a query: the area's module (e.g. `src/messages/get.rs`) → its `mod.rs`
  → a seed fixture in `fixtures/` if the test needs one.

## Checks

- `cargo test -p email_db_client` (needs local MacroDB: `just setup_macrodb`).

## Gotchas

- When extracting decisions into the email domain, keep the SQL guards,
  atomic predicates and lock order in these query files; return facts and
  statement outcomes, and let `email::domain` decide.
- Call `threads::update::sync_thread_attachment_flags` wherever a message's
  attachments change or a message is deleted; its MIME prefixes mirror the
  web client's filters and `threads::search_filters`.
- Whole-table backfills walk heap-block batches in short transactions
  (`backfill_attachment_kind_flags_in_blocks`), never one statement per
  mailbox.
- Code that stages, confirms or abandons a Gmail label write takes
  `lock_thread_label_writes` first. `insert_message_with_tx` keeps labels
  with an unexpired pending marker and changes only labels where Gmail
  disagrees with the `ResyncSnapshot`.
- Resolve provider deletions with
  `get_simple_message_by_provider_and_link_for_update` and hold that lock
  through cleanup; deletion may return `Deferred` while an accepted send owns
  the row.
- SQLx types a column read through a `LEFT JOIN` inside `LATERAL` as non-null:
  alias it `"name?"`, never `"name!"`.
- A query that claims rows (`upload_claimed_at`) returns every row it claims;
  abandoned attachments keep their claim and every claim query skips them.
- Document auto-import (`attachments/provider/upload.rs`) skips drafts;
  `document_email` cascades when a draft row is replaced.
- Route every new provider string column through `parse::service_to_db`
  (`varchar` clamping and NUL removal).
- Quote and alias camelCase columns; check the migrations for real spelling.
- Inbox membership rules live in both `recompute_thread_metadata` and
  `email`'s `thread_mail_projections_by_ids`; change them together.
- Undated provider drafts use creation time for All Mail; spam, junk and
  trash stay excluded. Keep ingestion, recomputation and cached projections
  aligned.
- The mailbox purge is storage-latency bound; a covering
  `(link_id, thread_id, id)` index was benchmarked and rejected.

## Related

- [Email backend](../../docs/architecture/email-backend.md),
  [database guide](../../docs/development/database.md)
- `crates/email/AGENTS.md`, `crates/macro_db_client/AGENTS.md`
