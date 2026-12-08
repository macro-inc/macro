---
pr: 7577
title: "fix(database-sql): preserve repeated selected column values"
date: 2026-10-06
area: "database-sql"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/src/engine/test.rs"
  - "crates/database_sql/src/engine/test/projection.rs"
  - "crates/database_sql/src/fold.rs"
severity: user-facing
source: enriched
---

# fix(database-sql): preserve repeated selected column values

[#7577](https://github.com/macro-inc/macro/pull/7577), merged 2026-10-06.

## Symptom

Selecting the same database column twice returned null for the second alias.

## Root cause

`fold.rs` projected each selected column with `row.cells.remove(column)`, consuming the cell during its first use.

## Fix

The projection reads and clones the cell for each output column. Both aliases can receive its value while the source column is fetched once.

## How it was found

_not recorded_

## Prevention

`crates/database_sql/src/engine/test/projection.rs` covers repeated text and entity columns, aliases, row IDs, and missing cells.

## Prior art

None found.
