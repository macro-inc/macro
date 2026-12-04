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
source: backfilled
---

# fix(databases): stop row queries ordered by position or alias from panicking

[#8940](https://github.com/macro-inc/macro/pull/8940), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

`QueryDatabase` panicked on any row query (no `GROUP BY`, no aggregates) ordered by a select-list position or an `AS` alias, e.g. `SELECT name, amount FROM t ORDER BY 2` or `SELECT amount AS total FROM t ORDER BY total`:

```
internal error: entered unreachable code: row shapes order by columns only
  at crates/database_sql/src/fold/sort.rs:28
```

Resolve turned those keys into `OrderKey::Item`, but the row fold only sorts by column key. In production the panic failed the tool call and the agent's turn ended without a reply.

## Fix

- `resolve/select.rs`: in a row query, a position or alias key resolves to `OrderKey::Column` for the column it selects. These queries now sort like `ORDER BY <column>`. Grouped and aggregate queries still use item keys.
- `resolve.rs`: the `OrderKey::Item` doc now says when it is used.
- `fold/test.rs`: a regression test covering ordering by position and by alias.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
