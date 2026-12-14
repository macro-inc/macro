# email_messages

The `email_messages` rows and the rows written with them: provider message
ingestion (contacts upserted first, then the thread, messages, labels and
attachments in one transaction), message reads, read/starred and delivery updates, scheduled sends and their
retained-deletion bookkeeping. `core` holds the thread paging types (no I/O);
`outbound` holds the statements as free functions on a pool or on the
caller's connection, composed by the email adapters. Workflow policy lives in
`email_core`. Check the
[remaining boundaries](../../../docs/architecture/email-backend.md#remaining-boundaries-to-review)
before treating a helper as a statement-only port. No inbound layer.

## Checks

- `cargo test -p email_messages_core -p email_messages_outbound`
  (`SQLX_OFFLINE` unset; outbound needs a migrated MacroDB at `DATABASE_URL`,
  `just setup_macrodb`). Fixtures live in `fixtures/`; `email_outbound` and
  `email_service` tests load them too.

## Gotchas

- When extracting decisions into `email_core`, keep the SQL guards, atomic
  predicates and lock order here; return facts and statement outcomes.
- Call `email_threads`' `update::sync_thread_attachment_flags` wherever a
  message's attachments change or a message is deleted.
- `insert::insert_message_with_tx` writes Gmail's labels through
  `email_labels_core::resync::write_gmail_labels` under the thread lock, and
  attachments through `email_attachments`' `provider::insert_attachments` in
  the same transaction.
- Resolve provider deletions with
  `get_simple_message_by_provider_and_link_for_update` and hold that lock
  through cleanup; deletion may return `Deferred` while an accepted send owns
  the row.
- SQLx types a column read through a `LEFT JOIN` inside `LATERAL` as non-null:
  alias it `"name?"`, never `"name!"`.
- Route new provider string columns through `email_types::parse::service_to_db`.
- Quote and alias camelCase columns; check the migrations for real spelling.
- Undated provider drafts use creation time for All Mail; spam, junk and trash
  stay excluded. Keep ingestion (`ingest`) aligned with `email_threads`
  recomputation.
- Queries that pick among or sweep across a user's links name every provider
  they decode (`IN ('GMAIL','OUTLOOK','IMAP')`); an unknown one must not hide or
  fail the user's other inboxes. IMAP reads mailbox facts like Outlook.
