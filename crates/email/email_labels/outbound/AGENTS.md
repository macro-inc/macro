# email_labels_outbound

Postgres statements for `email_labels_core`'s ports. Family guide:
[`email_labels`](../AGENTS.md).

## Map

- `pg`: `PgLabelState` (caller's connection or transaction) and
  `PgLabelCatalog` (pool), the only public items.
- `get`, `insert`, `delete`, `pending_writes`, `thread_gain`: the statements.

## Boundaries

- Depends inward on `email_labels_core`; label policy stays there.

## Checks

- `cargo test -p email_labels_outbound` (`SQLX_OFFLINE` unset; migrated MacroDB
  at `DATABASE_URL`). Fixtures live in `../fixtures`.
