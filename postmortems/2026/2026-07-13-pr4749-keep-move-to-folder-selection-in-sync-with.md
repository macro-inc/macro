---
pr: 4749
title: "fix(soup): keep move-to-folder selection in sync with visible items"
date: 2026-07-13
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/BulkMoveToProjectView.tsx"
severity: user-facing
source: enriched
---

# fix(soup): keep move-to-folder selection in sync with visible items

[#4749](https://github.com/macro-inc/macro/pull/4749), merged 2026-07-13.

## Symptom

Filtering folders in the bulk Move to folder dialog and pressing Enter could move selected items to the wrong folder.

## Root cause

`updateFlattenedProjects` reset the move target only when `focusedIndex` was out of range. A filtered list could preserve the index while replacing the row it represented.

## Fix

`BulkMoveToProjectView.tsx` checks whether the selected folder remains visible. It selects the folder at the clamped index when needed and clears the selection when nothing matches.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
