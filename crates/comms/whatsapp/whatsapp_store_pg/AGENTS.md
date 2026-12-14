# whatsapp_store_pg

Postgres implementation of every `whatsmeow::store` trait for one linked
account, with per-account envelope encryption through `macro_kms` (a `DataKeyWrapper`-wrapped
data key, AES-256-GCM per value) and lease fencing. The threat model is the crate doc in `src/lib.rs`.
Account, pairing and lease rows belong to the linked-domain migration; taking
leases and running clients to `services/whatsapp_session_service`.

## Recipes

- A new whatsmeow store trait: a `StoreName` variant in `src/cipher.rs`, the
  impl in `src/store/<area>.rs`, tests in `src/store/<area>/test.rs`. Point and
  prefix lookups use `whatsapp_store_value`; a store needing ordering, ranges or
  deletes by age gets its own table.

## Checks

- `just rust-test -p whatsapp_store_pg` with `DATABASE_URL` on a database with the
  MacroDB migrations applied.
- `just clippy -p whatsapp_store_pg --all-targets`.

## Gotchas

- Every write goes through `begin_write` (fencing), and a value's key parts
  (associated data: account | store | key) must match between `seal` and
  `open`, or it stops decrypting. Never move or rename a stored key without
  re-encrypting (see `move_signal_user`).
- Read-modify-write operations take `lock_device` (`FOR NO KEY UPDATE` on the
  device row); plain writes don't.
- `PgWhatsAppStore::seal`/`unseal(purpose, …)` encrypt blobs kept outside the
  store (media locators) under the account's data key with associated data
  `account | "sealed" | purpose`, so they never open as a store value or for
  another purpose or account.
- whatsmeow errors come back as `StoreError::Internal`; use `is_fenced` to
  detect a lost lease.
- Data keys unwrap only with the configured KMS key (`DataKeyWrapper::pinned`),
  never the row's `kms_key_id`: changing the key means relinking accounts.
- The context (`whatsapp-session`, `user-id`, `account-id`), the per-value
  associated data and the column layout are pinned by `src/kms/test.rs` and
  `src/cipher/test.rs` (old-writes/new-reads); a change there makes every stored
  device unreadable.
- Tests use `macro_kms::FakeKms`; a different configured key id stands in for a
  key KMS lost (the fake binds the key id, not a per-instance secret).
- Deleting the device row deletes the keys; it does not unlink the device at
  WhatsApp.
