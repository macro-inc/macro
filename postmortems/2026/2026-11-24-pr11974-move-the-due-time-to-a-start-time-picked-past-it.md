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
source: backfilled
---

# fix(tasks): move the due time to a start time picked past it

[#11974](https://github.com/macro-inc/macro/pull/11974), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Picking a start time from the dates picker's time list, on a task whose due date has a time and no start (or a start after the due date), set the start on its own, so the picker showed a start after the due date; on a saved task the server kept the start on the due date while the picker went on showing the picked time until a reload. Such a start now moves the due date to the same moment, as a due time picked before the start already moves the start, and both ends save with the due date first. A first start time now falls on the due date's day rather than today, as due times fall on the start's day, so a start time on an overdue task no longer pulls its due date to today; and a narrow list cell reads a range whose ends are the same moment as one time (`Nov 24, 1pm`, not `Nov 24, 1–1pm`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx`
- `apps/web/src/features/property/utils/start-due.test.ts`

## Prior art

_not recorded_
