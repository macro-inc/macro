# email_links

The `email_links` rows (one connected inbox each), their
`email_links_history` and each Gmail link's `email_gmail_histories` cursor. `core`
holds the ports and read models (no I/O); `outbound` (`PgEmailLinks`)
implements them over one pool. Writes that must commit with other email rows
take the caller's connection: `upsert_link`, `upsert_gmail_history` and
`delete_marked_link`. No inbound layer: hosts call the ports.

## Checks

- `cargo test -p email_links_outbound` (`SQLX_OFFLINE` unset, migrated
  MacroDB).

## Gotchas

- Queries that pick among or sweep across a user's links name every provider
  they decode (`IN ('GMAIL','OUTLOOK','IMAP')`); one link of a newer provider
  must not hide or fail the user's other inboxes. Lookups of one link by id
  stay unfiltered.
- `EmailLinksError::Database` keeps the `sqlx::Error` as its source: the
  email service finds lock timeouts (55P03) and SQLSTATEs in the chain.
- A link marked `deleting_at` never syncs again and `upsert_link` refuses to
  revive it; the purge deletes the row once everything under it is gone.
- Health writes (`set_needs_reauth`, `clear_needs_reauth`) give up after a
  short lock timeout rather than wait behind a CRM population's share lock.
