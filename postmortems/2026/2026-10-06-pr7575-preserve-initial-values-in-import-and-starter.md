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
source: enriched
---

# fix(databases): preserve initial values in import and starter history

[#7575](https://github.com/macro-inc/macro/pull/7575), merged 2026-10-06.

## Symptom

CSV-imported and starter database rows showed empty creation values in their history despite containing cells.

## Root cause

The import and starter adapters recorded creation entries without collecting the inserted values into the journal's after image.

## Fix

`pg_cell_store/transfer.rs` and `pg_starter.rs` capture the inserted values for the creation journal. They record the cell image within the same transaction as the rows.

## How it was found

Two PostgreSQL tests reproduced empty after maps.

## Prevention

`crates/databases/src/outbound/pg_databases_repo/test/transfer.rs` covers imported values and empty rows. `crates/databases/src/outbound/pg_starter/test.rs` covers starter titles and select options.

## Prior art

None found.
