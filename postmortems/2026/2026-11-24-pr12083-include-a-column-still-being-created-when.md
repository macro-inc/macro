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
source: backfilled
---

# fix(database): include a column still being created when reordering

[#12083](https://github.com/macro-inc/macro/pull/12083), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Moving a database column right after adding one could fail with "The column order must include every column exactly once." The move was undone, and the new column stayed at the end of the table.

The reorder op was built when the move was requested, from the schema read before the new column landed. The base version was read at that moment too, and the create had already advanced it once the server answered. So the request sent a current version with a column set that was missing the new column, and the server refused it. A move made before the create answered failed as a version conflict instead, for the same reason.

## Fix

- `reorder`, the formula column that replaces another, and column deletion now build their ops and base version once no column creation is pending, including creations started while they wait (`schemaApplyAfterCreates`). Column creation itself still waits only on earlier creations, so it never waits on itself.
- Deleting a column also drops its local preview, so a column deleted before the schema showed it cannot reappear in later column orders.
- The order comes from the columns the grid shows. That list already holds a created column before the schema re-read reflects it, so the op names every server column.
- Controller tests hold column creations open while a reorder, a formula replacement or a deletion is requested, and add a column while a reorder waits. They assert the sent op lists every column at the version the creations left. Each failed before the fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database/primitives/database-controller.test.ts`

## Prior art

_not recorded_
