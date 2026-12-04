---
pr: 10764
title: "fix(database): add a column while a column name is being edited"
date: 2026-11-13
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
severity: user-facing
source: backfilled
---

# fix(database): add a column while a column name is being edited

[#10764](https://github.com/macro-inc/macro/pull/10764), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

With a column's name field focused, a click on **Add column** did nothing: the header flashed and no column appeared.

Mousedown on the button blurs the name field, and that blur saves the name. The save changes the table's columns, and the records view built the Add column button again from those columns (`props.addColumn?.(columns().length ? … )` re-ran on every column change). The press started on the old button and ended on its replacement, so the browser sent no click. In the browser trace on dev the button is the same node at `pointerdown` and `mousedown`, a new node at `focusout` and `mouseup`, and no `click` follows.

## Fix

- `DatabaseRecordsView` builds the Add column button in a memo keyed on its label ("Add column", or "Add first column" for an empty table), so renaming a column no longer replaces it. No timers.
- The name is still saved on blur, then the click adds the column.
- A new test in `database-records-view.test.tsx` changes a column's name and checks that the same button node stays mounted. It fails on main and passes here.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database/views/database-records-view.test.tsx`

## Prior art

_not recorded_
