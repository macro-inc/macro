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
source: backfilled
---

# fix(tasks): restore urgent-first priority groups

[#9363](https://github.com/macro-inc/macro/pull/9363), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Priority groups started following the stored low-to-high option order after generic property sorting was introduced. Group presentation must remain highest-priority first, independently of the selected item sort.

## Fix

- Reuse the board's canonical priority sequence in the shared REST/GraphQL group comparator, with the unset group last.
- Preserve item-sort direction and stored ordering for Status and custom properties.
- Add regression coverage for server ordering and absent option metadata, and document the presentation rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/grouped/api.test.ts`

## Prior art

_not recorded_
