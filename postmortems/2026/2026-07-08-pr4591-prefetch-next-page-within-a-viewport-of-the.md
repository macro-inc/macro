---
pr: 4591
title: "fix(soup): prefetch next page within a viewport of the bottom and show a loading indicator"
date: 2026-07-08
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): prefetch next page within a viewport of the bottom and show a loading indicator

[#4591](https://github.com/macro-inc/macro/pull/4591), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Soup list pagination only kicked in within a fixed 300px of the absolute bottom, so on slow connections (prod search pages take 1-2s) scrolling visibly stalls with no feedback. The fetch trigger is now viewport-relative (fires within one viewport of the bottom, keeping the old offset as a floor), and a "Loading more..." spinner row shows at the end of the list while the next page is in flight.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
