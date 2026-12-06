---
pr: 11923
title: "fix(tasks): fit the dates picker and read each date's own time"
date: 2026-11-23
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/StartDueEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueSelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueSelector.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueTimes.tsx"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): fit the dates picker and read each date's own time

[#11923](https://github.com/macro-inc/macro/pull/11923), merged 2026-11-23.

## Symptom

The task date picker could clip its calendar or footer, close after Add time, and truncate the due day in narrow cells.

## Root cause

The change-day calendar exceeded the picker width, picker height did not adapt to placement, and composer property objects remounted the pills after edits.

## Fix

The date editor fits the calendar and popover to available space. The composer keys pills by definition, and `start-due.ts` formats narrow ranges and reads whole-day versus timed ends independently.

## How it was found

_not recorded_

## Prevention

`features/property/utils/start-due.test.ts` covers date interpretation and formatting.

## Prior art

- [#11911](https://github.com/macro-inc/macro/pull/11911): Corrected which endpoint a task date edit changes.
