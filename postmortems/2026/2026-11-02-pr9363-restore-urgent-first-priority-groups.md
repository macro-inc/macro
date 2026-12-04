---
pr: 9363
title: "fix(tasks): restore urgent-first priority groups"
date: 2026-11-02
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/lib/queries/soup/grouped/api.test.ts"
  - "apps/web/src/lib/queries/soup/grouped/api.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/design/date-property-queries.md"
severity: user-facing
source: enriched
---

# fix(tasks): restore urgent-first priority groups

[#9363](https://github.com/macro-inc/macro/pull/9363), merged 2026-11-02.

## Symptom

Task priority groups could appear in low-to-high order.

## Root cause

The shared grouped comparator used the stored order of generic property options for the system Priority property.

## Fix

`grouped/api.ts` uses the board's canonical sequence for Priority groups and puts the unset group last. The comparator preserves the other property orders and item sorting.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/soup/grouped/api.test.ts` covers Priority order with and without option metadata.

## Prior art

None found.
