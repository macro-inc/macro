---
pr: 11911
title: "fix(tasks): stop a start date pick from changing only the due date"
date: 2026-11-23
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueSelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueSelector.tsx"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): stop a start date pick from changing only the due date

[#11911](https://github.com/macro-inc/macro/pull/11911), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Picking a start date in the dates picker could change the due date instead. Three things in the picker made that happen; this changes each.

- **A start day picked after the due date** used to become the due date and leave the start as it was. Now it becomes the start, and the due date moves with it, keeping the range's length (Nov 23 → Nov 27, start Dec 1 → Dec 1 → Dec 5). That is what a calendar event's end does when its start moves (`moveAllDayRange`, `moveTimedRange`), and what a start time already does in time mode. A start on or before the due date never moves the due date. The due date is saved first, so the server's start rule never clamps the new start. Times of day keep their clock time on the new days.
- **The calendar** used to move on to Due after every start pick, so a second click meant to correct the start changed the due date. Now it moves on only when the task had no start before, which is the case of setting a range for the first time.
- **The active field** is marked more clearly: a heavier ink outline and a full-ink label, as the design's active field has.

Left as it is: pills and cells still open on Due, as the due date did before start dates. The server rule for other writers (agents, the SDK, the board) is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx`
- `apps/web/src/features/property/editors/selectors/StartDueSelector.test.tsx`
- `apps/web/src/features/property/utils/start-due.test.ts`

## Prior art

_not recorded_
