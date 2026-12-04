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
source: backfilled
---

# fix(databases): trace read causes and refresh failures

[#7411](https://github.com/macro-inc/macro/pull/7411), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A database refresh warning currently leaves too little telemetry to distinguish a failed network read from a cache miss or explain why repeated SQL reads ran. Add read reasons, request policy, database/table identifiers, and structural engine error categories to the existing SQL spans. Emit correlated warnings for failed reads while suppressing the expected initial cache-only miss.

Carry the trigger through initial reads, statement/schema changes, refresh after writes, websocket updates, and cache recomputation. The existing row-refresh span now includes schema recovery from its start and reports safe identifiers and error categories without adding query text or cell values to warnings.

Validation:
- 71 targeted SQL driver, query, tracing, row-source, and table-controller tests passed.
- Full frontend TypeScript check and `just check` passed (existing driver promise-finally advisory only).
- Real Chromium ran synthetic initial/after-write/websocket/schema-change reads through the changed tracing code. Confirmed exported fields in local Tempo and a correlated structural failure warning in Loki, trace `2246e85071e657601bcb645c44afaa00`.
- Browser verification used synthetic inputs and local telemetry; no hosted user data was changed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/database-sql/trace.test.ts`
- `apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts`

## Prior art

_not recorded_
