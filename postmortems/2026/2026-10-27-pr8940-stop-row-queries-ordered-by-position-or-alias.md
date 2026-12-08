---
pr: 8940
title: "fix(databases): stop row queries ordered by position or alias from panicking"
date: 2026-10-27
area: "databases"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/src/fold/test.rs"
  - "crates/database_sql/src/resolve.rs"
  - "crates/database_sql/src/resolve/select.rs"
severity: user-facing
source: enriched
---

# fix(databases): stop row queries ordered by position or alias from panicking

[#8940](https://github.com/macro-inc/macro/pull/8940), merged 2026-10-27.

## Symptom

The QueryDatabase tool could end an agent turn without a reply when sorting an ordinary row query.

## Root cause

`resolve_order` produced an item sort key for a row projection, while the row fold expected a column key.

## Fix

`crates/database_sql/src/resolve/select.rs` resolves positional and aliased row sort keys to the selected columns. Grouped and aggregate queries retain item keys.

## How it was found

The tool logged an unreachable-code panic in `crates/database_sql/src/fold/sort.rs`.

## Prevention

`crates/database_sql/src/fold/test.rs` adds `row_queries_order_by_position_and_alias`.

## Prior art

None found.
