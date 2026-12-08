# seed_cli

## What it is

Scenario seeding commands and their database adapter.

## Start here

- `src/service/db.rs`: seeding operations and the mockable database boundary.
- `src/service/db/sql_types.rs`: private PostgreSQL access-level codec. Public
  scenario arguments keep the neutral `AccessLevel` from
  `permissions_types::share_permission::access_level`.

## Boundaries

- Keep scenario choices in commands and convert neutral permission values at
  the database bind. Do not expose private SQL representations in mock APIs.

## Checks

- `cargo test -p seed_cli` with `SQLX_OFFLINE` unset and local MacroDB available.
