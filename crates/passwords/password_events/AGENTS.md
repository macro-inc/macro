# password_events

Kafka event models for `macro.passwords` (committed vault facts addressed to
one account, keyed by user) and `macro.password_vault` (`src/vault.rs`: id-only
hints that a team vault's metadata changed, keyed by vault id, which is the
team id). Publishing lives in document_storage_service's `passwords` outbox.
Who receives each event outside Macro is its `EventAccess` in `src/events.rs`
(vault hints are internal); delivery is `crates/integrations/webhook` and
`crates/platform/events/event_stream`.
Check: `just rust-test -p password_events --all-features`.

- `event_type` names are public webhook event names; renaming one breaks SDK
  and webhook consumers.
- Events are refresh hints, never grants or secret material. The routing
  `recipient_user_id` is stripped before webhook delivery.
- Vault hints carry ids only: readers re-read through the passwords service as
  themselves. They are published best effort after commit, so readers re-read
  the vault when they (re)subscribe.
