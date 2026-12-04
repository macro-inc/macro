---
pr: 12083
title: "fix(database): include a column still being created when reordering"
date: 2026-11-24
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/primitives/database-controller.test.ts"
  - "apps/web/src/features/database/primitives/database-controller.ts"
severity: user-facing
source: enriched
---

# fix(database): include a column still being created when reordering

[#12083](https://github.com/macro-inc/macro/pull/12083), merged 2026-11-24.

## Symptom

Moving a database column immediately after creating one could be rejected and roll back the move.

## Root cause

`database-controller.ts` built the operation from the old column set before the pending creation landed. The operation and its base version could then describe different schemas.

## Fix

`schemaApplyAfterCreates` waits until pending column creation finishes before reading the current schema and version. Reorder, replacement formula creation, and column deletion use it.

## How it was found

The server returned the missing-column order error or a version conflict depending on timing.

## Prevention

`apps/web/src/features/database/primitives/database-controller.test.ts` adds cases for operations waiting on a column creation.

## Prior art

None found.
