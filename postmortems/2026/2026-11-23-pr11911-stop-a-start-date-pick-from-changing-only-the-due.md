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
source: enriched
---

# fix(tasks): stop a start date pick from changing only the due date

[#11911](https://github.com/macro-inc/macro/pull/11911), merged 2026-11-23.

## Symptom

Picking a start date could change only the due date, and clicking a second day could change the wrong field.

## Root cause

The date helper redirected a start pick past the due date to the due field. The selector also switched the active field to Due after every start pick.

## Fix

Move the full range when a new start falls after due and preserve its length and clock times. In `StartDueSelector.tsx`, advance to Due only when setting the first start and make active focus clearer.

## How it was found

_not recorded_

## Prevention

Add range and field interaction cases in `start-due.test.ts`, `StartDueSelector.test.tsx`, and `StartDueEditor.test.tsx`.

## Prior art

None found.
