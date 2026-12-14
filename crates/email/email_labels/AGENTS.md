# email_labels

Email labels: each mailbox's label catalog, which labels each message carries,
and the Gmail label writes Macro has staged but Gmail has not confirmed
(crate doc in `core/src/lib.rs`). Layers: [`core`](core/AGENTS.md),
[`outbound`](outbound/AGENTS.md).

## Scope

- Owns `email_labels`, `email_message_labels` and
  `email_gmail_pending_label_writes`. Not here: Outlook category writes
  (`crates/email/email/outbound` `mailbox_pg`), read and starred flags
  (`email_core::message_labels::flags`), message ingestion
  (`email_messages_outbound::insert`).
- `core/src/state.rs`: pending-write folding, fallback restoration, batch
  validation and catalog policy. `core/src/resync.rs`: which of Gmail's labels a
  write keeps.
- `PgLabelState` runs on the caller's connection or transaction; `PgLabelCatalog`
  on a pool. Callers compose them where the write must commit with their own
  statements (`email_outbound`, `email_messages_outbound`, `email_service`).

## Checks

- `just rust-test -p email_labels_core -p email_labels_outbound` (`SQLX_OFFLINE`
  unset; outbound needs a migrated MacroDB at `DATABASE_URL`).

## Gotchas

- Code that stages, confirms or abandons a Gmail label write takes
  `lock_thread_label_writes` first, in the same transaction. A write that
  reports thread gains reads `absent_from_thread` before and
  `carried_by_messages` after, under that lock.
- Message ingestion keeps labels with an unexpired pending marker and changes
  only labels where Gmail disagrees with the `ResyncSnapshot`
  (`resync::write_gmail_labels`).
