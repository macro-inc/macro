---
pr: 3083
title: "fix(kommand): skip scroll-to-index when items fit container"
date: 2026-05-05
area: "kommand"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(kommand): skip scroll-to-index when items fit container

[#3083](https://github.com/macro-inc/macro/pull/3083), merged 2026-05-05.

## Symptom

The search row briefly disappeared when tabbing between command menu categories.

## Root cause

In `VirtualizedCommandList` in `CommandMenu.tsx`, `scrollToIndex` moved the scroll offset while the results container's height was still transitioning.

## Fix

Skip automatic scrolling when the list's total row height fits its final maximum height. Keep nearest-item scrolling for longer lists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3075](https://github.com/macro-inc/macro/pull/3075): addressed selection across command-menu category tabs.
