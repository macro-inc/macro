# email_db_client

## What it is

Part of the Email feature: SQLx access to MacroDB's email tables — messages,
threads, contacts, labels, links, attachments, sync tokens, CRM cleanup and
backfill — plus legacy storage/workflow helpers that remain to be separated.

## Start here

- `src/lib.rs`: the module list, one per table/feature area, mirroring
  `macro_db_client`'s layout.
- `src/parse/`: service↔DB type conversion (`db_to_service.rs`,
  `service_to_db.rs`) and column-length limits (`column_limits.rs`).
- `README.md`: local test-database setup.

## Scope

- Owns: email-table statements, relational predicates and transaction-scoped
  storage operations. The schema lives in `crates/macro_db_client/migrations/`.
- Put new workflow policy in `crates/email` and provider protocol implementations
  in `email_api_client`. Preserve SQL guards and lock order when extracting
  existing Rust decisions into domain services.
- Purge batching/cursors/pacing, pending-label folding/restoration and scheduled
  claim/identity/deletion decisions now live in the email domain. Legacy
  ingestion/savepoints, label mapping during ingestion, parsed-read assembly,
  contact normalization and backfill lease/completion composites remain. See the
  [backend architecture](../../docs/architecture/email-backend.md#remaining-boundaries-to-review)
  before treating a helper as a statement-only port.

## Boundaries

- Depends on: `models_email`, `models_pagination`, `email_utils`.
- Used by: `crates/email`, `crates/search_service`, `services/calendar_service`,
  `services/authentication_service`, `services/search_processing_service`,
  `services/email_service`.

## Recipes

- Add a query to an existing table: the module in `src/<area>/` (e.g.
  `src/messages/get.rs`) → its `mod.rs` → a fixture under `fixtures/*.sql` if
  the test needs seed data.
- Add a column or table: see `crates/macro_db_client/AGENTS.md` (this crate
  only owns queries, not migrations).

## Checks

- `cargo test -p email_db_client` (`SQLX_OFFLINE` unset; requires local
  MacroDB — `just setup_macrodb`).
- Run root `just check` for shared formatting, dependency and code-rule checks.

Parsed message responses expose the draft generation captured in the same SQL snapshot as their content.

## Gotchas

- Thread attachment flags (`has_calendar_attachment`, `has_pdf_attachment`,
  `has_image_attachment`, `has_document_attachment`) back the CalendarOnly and
  Attachment email filters. Call `threads::update::sync_thread_attachment_flags`
  wherever a message's attachments change or a message is deleted; the MIME
  prefixes in `threads/update.rs` mirror the web client's attachment filters.
  Search reads attachment kinds per page from `email_attachments` with the
  same prefixes (`threads::search_filters`), since the kind flags are not
  backfilled everywhere.
- A backfill over every mailbox walks the source table in heap-block batches,
  one short transaction each (`backfill_attachment_kind_flags_in_blocks`): a
  statement per mailbox reads the whole table again for each large one and
  holds its row locks until the mailbox is done.
- Undated provider drafts use creation time for All Mail eligibility; spam/junk
  and trash remain excluded, including the timestamp override for synced Macro
  drafts. Keep ingestion, recomputation, and cached projections aligned.

- Message deletion may return `Deferred` while an accepted send owns the row; reconcile retained deletions under the message lock and compare both provider identity and draft generation.
- Resolve provider deletions with `get_simple_message_by_provider_and_link_for_update` inside the deletion transaction; retain the message lock through cleanup and deletion so Send completion or Undo cannot invalidate the snapshot.

- Scheduled delivery and durable Send share `email_draft_provider_attachment_ids`
  for native/forwarded identities, honoring removals and copied-upload deduplication.

- Forwarded-attachment delivery reads preserve `source_link_id` from the original
  message; the destination draft inbox is only the query access scope.
- `insert_message_with_tx` leaves labels with an unexpired
  `email_gmail_pending_label_writes` marker, and the read and starred flags
  they drive, in their local state when it re-syncs a stored message. Given a
  `ResyncSnapshot` from before the Gmail fetch, it changes only labels where
  Gmail disagrees with that snapshot, so a write made during the fetch stays.
- Label-state queries return facts and selected fallback rows to
  `email::domain::message_labels::state`; that domain folds turns, partitions
  restorations, validates batches, and interprets affected counts. Keep the
  atomic sequence/expiry/fallback predicates in the existing SQL. The ingestion
  helper `labels::insert::insert_message_labels` still owns its legacy mapping
  until the ingestion workflow moves.
- `email_gmail_pending_label_writes` keeps one row per write on a message's
  label, newest by `seq` (staging order, which write ids need not follow).
  Only the newest row's write sends; older ones wait while a newer row hasn't
  expired, so abandoning a write can put the label back for the newest older
  write whose row hasn't expired (`label_present`) or the state before it
  (`label_present_before`, passed on by older writes given up). Code that
  stages, confirms or abandons a Gmail label write takes
  `lock_thread_label_writes` for its threads first.
- `links::delete` exposes the unchanged transaction-scoped purge SQL; the
  email domain owns batching, cursor/finished-thread selection, pacing and
  completion. Purge workflow tests live beside `email`'s mailbox-purge adapter.
- The mailbox purge is bound by storage latency: a
  500-message batch reads about as many pages as its rows, TOAST and child
  rows occupy, so its time tracks per-read latency. A covering
  `(link_id, thread_id, id)` index for its walk only moves the SELECT's heap
  reads into the DELETE; it was benchmarked and rejected. A restarted purge
  rescans the dead index entries the earlier run left until vacuum can remove
  them.
- SQLx can't see that a column read through a `LEFT JOIN` inside a `LATERAL`
  subquery can be NULL and types it non-null from the table. Alias such
  columns `"name?"`, and never force `"name!"` on one; `from_contact_id` is
  nullable and `ON DELETE SET NULL`, so contact columns are often NULL.
- A query that claims rows (`upload_claimed_at`) must return every row it
  claims: read optional columns such as the sender through a `LEFT JOIN`. A
  claimed attachment the caller never sees is never uploaded, and the Outlook
  projection waits on its claim forever. An abandoned attachment
  (`upload_abandoned_at`) keeps its claim on purpose, so claims skip it; a
  query that waits on, releases or reclaims claims (`oldest_pending_upload_claim`,
  `release_upload_claim`, the projection's stale-claim release) must leave it out.
  The new-mail claims return each claim's `upload_claimed_at` from the claiming
  statement (`ClaimedAttachment`); a write that must apply only while that claim
  holds compares the column with it.
- The document auto-import (`attachments/provider/upload.rs`: the new-mail
  claims and both backfill queries) skips drafts. A draft's row is deleted
  when it is saved again, sent or discarded, and `document_email` cascades
  with it, so an imported draft attachment would stay in Drive as a plain
  file. Media uploads to static files still include drafts.
- The message and contact inserts write provider strings through
  `parse::service_to_db`, which clamps them to their `varchar` widths
  (`column_limits`) and removes NUL characters (`nul_characters`), which no
  `text`, `varchar` or `jsonb` value can hold. Route a new provider string
  column of theirs through both.
- Quote and alias camelCase columns to Rust field names; check
  `crates/macro_db_client/migrations/` for real column spelling, don't guess.
- A Macro draft (no provider id, or a live `email_mailbox_drafts` row) puts its
  thread in the inbox only when `email_threads.has_received_mail` is true.
  Provider mail puts it there only while in the inbox and in neither Trash
  nor Spam: a staged Trash or Report spam write leaves the message's INBOX
  label until Gmail's sync drops it (Gmail takes INBOX off mail that gains
  TRASH) or the INBOX removal lands. `recompute_thread_metadata` and
  the email crate's `thread_mail_projections_by_ids` restate these rules;
  change both together.

## Related

- Rules: `.agents/rules/rust/db.md` · Docs: `docs/development/database.md`

- Scheduled-message reads and upserts preserve nullable agent correlation across delivery claims and retries.
- Delivery, sent-identity and retained-deletion queries expose facts and statement outcomes to `email::domain::scheduled_delivery`; call that domain for claim, completion, adoption and deletion decisions. Keep SQL predicates and lock order in these query files; dormant legacy attachment mutation and schedule helpers remain unchanged.
- Lock a message before its attachments in any write that moves or deletes an attachment. A document link locks its attachment's message before its foreign key check (`document_email_participants_lock_linked_message`), and adoption locks the local message in the completion's fence (`message_sent`) and the imported one in `sent_identity::imported_message` before it moves or deletes an attachment. The mailbox purge locks its batch's messages in `links::delete::delete_message_attachments`. A writer that holds an attachment and then waits for its message deadlocks with them.
