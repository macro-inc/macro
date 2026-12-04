---
pr: 3185
title: "fix(ui): tabs chevron && resize handle"
date: 2026-05-11
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/core/component/Resize/Resize.tsx"
severity: user-facing
source: enriched
---

# fix(ui): tabs chevron && resize handle

[#3185](https://github.com/macro-inc/macro/pull/3185), merged 2026-05-11.

## Symptom

Collapsed Soup tabs lacked a visible dropdown indicator.

## Root cause

The trigger in `CollapsedSoupViewTabs` rendered without a chevron.

## Fix

Add a down chevron to the trigger in `soup-view-tabs.tsx`. Update the resize gutter's visual state classes in `js/app/packages/core/component/Resize/Resize.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
