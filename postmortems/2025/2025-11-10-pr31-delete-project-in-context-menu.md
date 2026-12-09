---
pr: 31
title: "fix(unified-list): delete project in context menu"
date: 2025-11-10
area: "unified-list"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
severity: user-facing
source: enriched
---

# fix(unified-list): delete project in context menu

[#31](https://github.com/macro-inc/macro/pull/31), merged 2025-11-10.

## Symptom

Projects could not be deleted from the unified list context menu.

## Root cause

The delete mutation in `js/app/packages/macro-entity/src/queries/dss.ts` rejected types
other than chat and document.

## Fix

The mutation now delegates to `deleteItem` with the entity ID and type and reads success
from the shared operation. `js/app/packages/app/component/UnifiedListView.tsx` adjusts
the menu condition for projects so the project delete action can be offered.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
