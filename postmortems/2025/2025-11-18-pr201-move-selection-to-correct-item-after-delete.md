---
pr: 201
title: "fix(soup): move selection to correct item after delete"
date: 2025-11-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
severity: user-facing
source: enriched
---

# fix(soup): move selection to correct item after delete

[#201](https://github.com/macro-inc/macro/pull/201), merged 2025-11-18.

## Symptom

Deleting items from Soup could leave the wrong item selected.

## Root cause

`createNavigationEntityListShortcut` in `SoupContext.tsx` updated selection from `entitiesForAction.afterEntity` in the keyboard handler rather than deriving the successor in the delete action.

## Fix

The delete action identifies the last affected row in the current entity list before deletion. On success, it updates `selectedEntity` and `highlightedId` to the next row when one exists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
