---
pr: 7575
title: "fix(databases): preserve initial values in import and starter history"
date: 2026-10-06
area: "databases"
crates:
  - "databases"
paths:
  - "crates/databases/src/domain/journal.rs"
  - "crates/databases/src/outbound/pg_cell_store/transfer.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/transfer.rs"
  - "crates/databases/src/outbound/pg_starter.rs"
  - "crates/databases/src/outbound/pg_starter/test.rs"
severity: user-facing
source: backfilled
---

# fix(databases): preserve initial values in import and starter history

[#7575](https://github.com/macro-inc/macro/pull/7575), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

CSV imports and the Getting started example stored their cells but recorded an empty `after` value map in each row's creation history. Record the inserted text and select values in the existing creation journal entry, within the same transaction as the rows.

Two PostgreSQL regression tests failed before the fix with `after: {}` and now pass. They cover quoted text, line breaks, leading-zero identifiers, empty imported rows, and starter titles/select options. Existing historical entries are not backfilled.

Validation used a new isolated PostgreSQL 18 database with every repository migration applied, from the repository root inside Nix with `SQLX_OFFLINE` unset:

- `cargo test -p databases --features postgres,inbound,ai_tools,gateway,entity_mutation -- --test-threads=4`: 326 baseline tests passed; 328 passed after the fix.
- `cargo test -p databases_sql --features ai_tools -- --test-threads=4`: 51 passed.
- `cargo test -p entity_access database -- --test-threads=4`: 21 passed, including channel access, database-row grants, and receipt scoping.
- `just check` and `git diff --check`: passed.

Hexagonal boundaries checked: the domain journal receives a typed cell image; outbound adapters collect it from the values they persist. Authorization stays in the existing domain services and receipt boundary. SQL, schema, and transaction boundaries are unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
