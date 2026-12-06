---
pr: 2399
title: "fix[soup]: space at end of list"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix[soup]: space at end of list

[#2399](https://github.com/macro-inc/macro/pull/2399), merged 2026-04-06.

## Symptom

The Soup list ended flush with its final item.

## Root cause

`SoupViewList` rendered the last row without trailing spacing.

## Fix

`js/app/packages/app/component/next-soup/soup-view/soup-view.tsx` renders an `h-15`
spacer after the last row. Earlier rows keep their normal spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
