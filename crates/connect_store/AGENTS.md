# connect_store

## What it is

Connect's own Postgres: `migrations/`, the pool settings, and the adapters that
implement every context's storage port (`PostgresRepository`, `PgAdminStore`,
`PgSlackHomeStore`).

## Scope

- Owns: every SQL query Connect runs, and its schema.
- Not here: the ports themselves → each context's `domain`.

## Boundaries

- Depends on every context crate without default features (domain only).

## Checks

- `DATABASE_URL=<a Postgres you may create databases on> cargo nextest run -p
  connect_store`. Each test makes its own database from `template0`.

## Gotchas

- Queries are runtime-checked (`#[expect(clippy::disallowed_methods)]`); don't
  add `query!` until this crate has an offline cache.
- Migrations are frozen as applied: add a new one, never edit one.
- `test-support` carries `TestDatabase` and seed rows for `connect_server`.
