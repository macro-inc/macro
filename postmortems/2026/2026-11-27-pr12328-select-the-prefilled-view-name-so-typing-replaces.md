---
pr: 12328
title: "fix(saved-views): select the prefilled view name so typing replaces it"
date: 2026-11-27
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/components/saved-view-dialog.test.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-dialog.tsx"
severity: user-facing
source: backfilled
---

# fix(saved-views): select the prefilled view name so typing replaces it

[#12328](https://github.com/macro-inc/macro/pull/12328), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-42: Save view dialog prefills the name 'New view' unselected, so typing a name appends to it ('New viewExplore view')

## Fix

The shared saved-view form (used by Email, Tasks and Projects) focused its name field with the caret after the prefilled name, so typing appended to it. The field now selects its text when it takes focus, so typing replaces the default name.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-42-view-name-prefill/evidence/after.out` (same native run: the name opens selected and the field, page header and sidebar draft all read "Explore view") and `evidence/after-unit-test.log`
- **Checks:** `just check`, `bun run type-check`, `bun run test src/features/saved-views src/features/tasks-view src/features/email-view src/features/projects` (888 passed, including the new `saved-view-dialog.test.tsx`)

## Prior art

_not recorded_
