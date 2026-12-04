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
source: enriched
---

# fix(database): add a column while a column name is being edited

[#10764](https://github.com/macro-inc/macro/pull/10764), merged 2026-11-13.

## Symptom

Clicking Add column while editing an existing column name could save the rename but fail to add a column.

## Root cause

The name field's blur updated the column list. `DatabaseRecordsView` rebuilt the add button before mouse-up, so the original press never became a click.

## Fix

`database-records-view.tsx` builds the button from a memo keyed on its label. Renaming a column leaves the button mounted while the click completes.

## How it was found

A development browser trace showed the button node replaced between mouse-down and mouse-up, with no ensuing click.

## Prevention

`apps/web/src/features/database/views/database-records-view.test.tsx` verifies the button survives a column rename.

## Prior art

None found.
