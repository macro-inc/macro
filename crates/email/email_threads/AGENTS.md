# email_threads

The `email_threads` rows: provider identity, the denormalized thread state
recomputed from a thread's messages (inbox and All Mail times, read, signal,
calendar and attachment-kind flags), and the thread reads search and the sync
jobs need. `core` holds the domain types and constants (no I/O); `outbound`
holds the statements as free functions on a pool or on the caller's
connection, composed by the email adapters. No inbound layer.

## Checks

- `just rust-test -p email_threads_core -p email_threads_outbound` (`SQLX_OFFLINE`
  unset; outbound needs a migrated MacroDB at `DATABASE_URL`). Fixtures live in
  `fixtures/`; `email_messages`, `email_attachments` and `email_outbound` tests
  load them too.

## Gotchas

- Call `update::sync_thread_attachment_flags` wherever a message's attachments
  change or a message is deleted; the MIME prefixes in
  `core/src/attachments.rs` mirror the web client's filters and
  `search_filters`.
- Whole-table backfills walk heap-block batches in short transactions
  (`backfill_attachment_kind_flags_in_blocks`), never one statement per mailbox.
- Inbox membership rules live in both `recompute_thread_metadata` and
  `email`'s `thread_mail_projections_by_ids`; change them together.
- Undated provider drafts use creation time for All Mail; spam, junk and trash
  stay excluded. Keep ingestion (`email_messages_outbound::ingest`), recomputation
  and cached projections aligned.
- Take `provider_identity::lock_provider_thread` before a provider
  conversation's thread or message row locks, and hold the transaction for the
  whole write: sync and delivery completion share that lock order.
