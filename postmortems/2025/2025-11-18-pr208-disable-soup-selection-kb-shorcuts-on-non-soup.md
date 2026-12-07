---
pr: 208
title: "fix(soup): disable soup selection kb shorcuts on non soup content"
date: 2025-11-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
severity: user-facing
source: enriched
---

# fix(soup): disable soup selection kb shorcuts on non soup content

[#208](https://github.com/macro-inc/macro/pull/208), merged 2025-11-18.

## Symptom

Soup selection shortcuts were active while the split displayed other content.

## Root cause

`createNavigationEntityListShortcut` in `js/app/packages/app/component/SoupContext.tsx` registered selection and entity-action shortcuts without requiring the split to show the unified list.

## Fix

The function derives `isViewingList` from the split content ID. It uses that condition for modifying or clearing selection, toggling an item, marking items done, and deleting items.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
