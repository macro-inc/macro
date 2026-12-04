---
pr: 3083
title: "fix(kommand): skip scroll-to-index when items fit container"
date: 2026-05-05
area: "kommand"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(kommand): skip scroll-to-index when items fit container

[#3083](https://github.com/macro-inc/macro/pull/3083), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When tabbing between command menu categories, the search row briefly disappeared because `scrollToIndex` ran during the 60ms results-container height transition, shifting `scrollTop` to bring the new selection into view in the not-yet-expanded container. Skipping the scroll when all items fit avoids the transient shift; long-list arrow-key scrolling still works.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
