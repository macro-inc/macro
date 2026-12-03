# pg_conflict_retry

## What it is

Retries a whole Postgres transaction that the server aborted to break a
deadlock (`40P01`) or a serialization conflict (`40001`). Used where
foreign-key cascades of unrelated deletes can cross: profile deletion
(`macro_db_client::user::delete_user`), table deletion and permanent
database deletion (`databases`).

## Boundaries

- Depends on: `sqlx` (error codes), `tokio-retry` (jittered backoff).
- Used by: `crates/macro_db/macro_db_client`, `crates/databases/databases` (outbound), `crates/databases/database_syncs` (outbound).

## Checks

- `cargo test -p pg_conflict_retry`

## Gotchas

- Wrap the whole transaction, from `begin` to `commit`, never a statement
  inside one: after an abort the transaction is dead, and only a fresh one
  can try again.
- Declare `conflict_retries = tracing::field::Empty` on the caller's span;
  the helper records it once, only when it retried.
- Not for lock timeouts (`55P03`): those mean wait less, not try again.
- Classify an adapter's own error type with `caused_by_conflict`, which
  walks the `source()` chain: a `downcast_ref::<sqlx::Error>()` on a boxed
  or transparently wrapped error misses it.
