---
pr: 7411
title: "fix(databases): trace read causes and refresh failures"
date: 2026-10-02
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/context/table-source.ts"
  - "apps/web/src/features/block-database/primitives/table-controller.ts"
  - "apps/web/src/features/block-database/queries/table-rows.ts"
  - "apps/web/src/lib/core/database-sql/driver.ts"
  - "apps/web/src/lib/core/database-sql/trace.test.ts"
  - "apps/web/src/lib/core/database-sql/trace.ts"
  - "apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts"
  - "apps/web/src/lib/queries/database-sql/create-database-sql-query.ts"
severity: user-facing
source: enriched
---

# fix(databases): trace read causes and refresh failures

[#7411](https://github.com/macro-inc/macro/pull/7411), merged 2026-10-02.

## Symptom

A database refresh warning did not identify whether a read failed on the network or missed the cache, or why repeated reads ran.

## Root cause

The SQL tracing code lacked read causes and request policy, and the refresh span omitted the initial schema recovery phase.

## Fix

Carry the read reason through initial, after-write, WebSocket, and recomputation paths. Record safe database and table identifiers, policy, and error categories in `database-sql/trace.ts` and suppress the expected initial cache-only miss.

## How it was found

_not recorded_

## Prevention

`core/database-sql/trace.test.ts` and `queries/database-sql/create-database-sql-query.test.ts` exercise the new tracing and read-reason propagation.

## Prior art

None found.
