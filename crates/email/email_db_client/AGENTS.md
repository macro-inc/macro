# email_db_client

SQLx access to MacroDB's email tables, plus legacy ingestion and workflow
helpers not yet moved into `crates/email`, which owns workflow policy. Check the
[remaining boundaries](../../../docs/architecture/email-backend.md#remaining-boundaries-to-review)
before treating a helper as a statement-only port.

## Checks

- `cargo test -p email_db_client` (local MacroDB: `just setup_macrodb`;
  [README](README.md)).

## Gotchas

- When extracting decisions into `email::domain`, keep the SQL guards, atomic
  predicates and lock order here; return facts and statement outcomes.
- Call `threads::update::sync_thread_attachment_flags` wherever a message's
  attachments change or a message is deleted; its MIME prefixes mirror the web
  client's filters and `threads::search_filters`.
- Whole-table backfills walk heap-block batches in short transactions
  (`backfill_attachment_kind_flags_in_blocks`), never one statement per mailbox.
- Code that stages, confirms or abandons a Gmail label write takes
  `lock_thread_label_writes` first. `insert_message_with_tx` keeps labels with
  an unexpired pending marker and changes only labels where Gmail disagrees
  with the `ResyncSnapshot`.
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
- Undated provider drafts use creation time for All Mail; spam, junk and trash
  stay excluded. Keep ingestion, recomputation and cached projections aligned.
- The mailbox purge is storage-latency bound; a covering
  `(link_id, thread_id, id)` index was benchmarked and rejected.
- Queries that pick among or sweep across a user's links name every provider
  they decode (`IN ('GMAIL','OUTLOOK','IMAP')`); an unknown one must not hide or
  fail the user's other inboxes. IMAP reads mailbox facts like Outlook.
- Lock a message before its attachments in any write that moves or deletes an
  attachment: a document link locks its attachment's message before its
  foreign key check (`document_email_participants_lock_linked_message`),
  adoption locks the local message in its fence and the imported one in
  `sent_identity::imported_message`, and the purge locks its batch in
  `links::delete::delete_message_attachments`. Taking an attachment first and
  then its message deadlocks with them.
