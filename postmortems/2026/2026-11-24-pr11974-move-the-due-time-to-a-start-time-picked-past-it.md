---
pr: 11974
title: "fix(tasks): move the due time to a start time picked past it"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueTimes.tsx"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: enriched
---

# fix(tasks): move the due time to a start time picked past it

[#11974](https://github.com/macro-inc/macro/pull/11974), merged 2026-11-24.

## Symptom

Choosing a task start time after its due time could show an invalid range that changed after reload.

## Root cause

The picker saved the start independently and could take today's date for a first start time even when a due day existed.

## Fix

Use the due day for an initial start time and advance the due end if the selected start crosses it. Save the due change first so the server accepts both values.

## How it was found

_not recorded_

## Prevention

Added date and time cases in `StartDueEditor.test.tsx` and `property/utils/start-due.test.ts`.

## Prior art

None found.
