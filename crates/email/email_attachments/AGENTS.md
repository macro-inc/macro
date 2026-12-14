# email_attachments

The `email_attachments` rows and the rows beside them: provider attachments
and their upload claims, draft and forwarded attachments, document links and
SFS mappings. `core` holds which attachments Macro imports as documents or
media (no I/O); `outbound` holds the statements as free functions on a pool or
on the caller's connection, composed by the email adapters. No inbound layer.

## Checks

- `cargo test -p email_attachments_core -p email_attachments_outbound`
  (`SQLX_OFFLINE` unset; outbound needs a migrated MacroDB at `DATABASE_URL`).
  Fixtures live in `fixtures/`; `email_service` tests load them too.

## Gotchas

- `core/src/filters.rs` builds the Rust classification and the SQL predicates
  the claiming queries embed from one list; add a MIME type or domain there,
  never in a query.
- A query that claims rows (`upload_claimed_at`) returns every row it claims;
  abandoned attachments keep their claim and every claim query skips them.
- `email_attachments.shown_inline` comes from the stored body
  (`insert_attachments`, or `fill_missing_shown_inline` at import and in the
  `backfill_shown_inline` CLI); NULL means not computed and counts as not inline.
- Document auto-import (`provider/upload.rs`) skips drafts;
  `document_email` cascades when a draft row is replaced.
- Draft and forwarded attachment writes take
  `lock_editable_attachment_message` (message, then schedule) so they
  serialize with send admission.
- Every write that changes a message's attachments recomputes the thread's
  flags through `email_threads`' `update::sync_thread_attachment_flags`.
