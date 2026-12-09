# whatsapp_e2e

End-to-end tests for WhatsApp linked devices: real session-service replicas
(supervisor, advisory locks, account runners, whatsmeow clients, the encrypted
Postgres device store) against `whatsapp_fake_server`, with DSS through
`WhatsAppService` and `ExternalChatService<WhatsAppProvider>`, all in one
`#[sqlx::test]` database. Nothing talks to WhatsApp or AWS: the KMS is `macro_kms::FakeKms`, and each
`SharedKms` uses its own key id, so a new one stands in for a lost key.
Scenarios are in `src/test.rs` and `src/test/`. See
[whatsapp_fake_server](../whatsapp_fake_server/AGENTS.md),
[whatsapp_session_service](../../../services/whatsapp_session_service/AGENTS.md) and
[whatsapp_linked](../../comms/whatsapp/whatsapp_linked/AGENTS.md).

## Checks

- `cargo test -p whatsapp_e2e` with `SQLX_OFFLINE` unset and `DATABASE_URL` at
  a migrated MacroDB. If the shared `macrodb` is stale, create and migrate your
  own `macrodb_<name>` (`sqlx migrate run --source
  crates/macro_db/macro_db_client/migrations`).

## Gotchas

- sqlx derives test database names from test paths: two concurrent runs of
  this crate against one Postgres server collide (`database ... already
  exists`). Run one at a time per server.
- `Replica::start` runs a replica on its own Tokio runtime; `kill()` drops it
  (sockets, lock connection and client die at once, like a crash) and
  `drain()` is SIGTERM.
- Waits are notifications, not polling: `src/watch_tables.sql` triggers
  `NOTIFY e2e_changed` and `wait_for_rows` re-checks on each. Add a table
  there when a test waits on it.
- A failed ingest wait prints the `whatsapp_inbound_event` and
  `external_chat_message` rows; start debugging there.
- Fake phones send each group message as a real phone does: a sender key
  distribution message in a per-device `pkmsg`, plus the `skmsg`, under one
  message ID. The service must ignore the key-only part.
- Fleet transport tests inject a permissive `SendRateLimiter`; DSS throttling is
  tested at the domain and Redis-adapter boundaries.
