---
pr: 8942
title: "fix(calendar): keep calendar picker rows across calendar list refetches"
date: 2026-10-28
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/data.md"
  - "apps/web/src/features/calendar/components/composer/EventForm.calendar-refetch.test.tsx"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): keep calendar picker rows across calendar list refetches

[#8942](https://github.com/macro-inc/macro/pull/8942), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

With an Outlook calendar connected, the calendar list refetches every 30 seconds, and Solid Query returns new objects on each refetch. The open calendar picker in the new-event form rebuilt its rows, the focused row left the page, and the picker closed. A click or key press after the close missed the Outlook row, so the event stayed on the Google calendar. To a user the Outlook calendar looked impossible to pick, and a browser test saw the modal scrim take the click.

## Fix

- Reconcile the visible calendar list by calendar id on the REST and cache paths (`reconcile: 'id'` in `calendars.ts`). Unchanged calendars keep their objects, so the picker keeps its rows, focus, and open state. Renames, recolors, and sync errors still reach every reader, because reconcile updates changed fields in place.
- Rejected memoizing option identity inside the composer. It would fix one picker and leave other readers of the same polled list to rebuild.
- Add a component test that opens the picker, refetches the list with unchanged calendars, and picks the Outlook calendar from the keyboard.
- Extend FE-49 in the web data rule: a query that refetches under open lists and pickers reconciles by id.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.calendar-refetch.test.tsx`

## Prior art

_not recorded_
