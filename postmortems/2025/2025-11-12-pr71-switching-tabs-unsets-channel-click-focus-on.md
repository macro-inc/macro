---
pr: 71
title: "fix: switching tabs unsets channel click focus on first click"
date: 2025-11-12
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix: switching tabs unsets channel click focus on first click

[#71](https://github.com/macro-inc/macro/pull/71), merged 2025-11-12.

## Symptom

Switching Soup tabs and immediately clicking an item could briefly activate the destination split before focus jumped back to Soup.

## Root cause

The debounced focus listener in `SplitLayout.tsx` could activate the Soup split after the click handler had activated the target split. The row's default mouse-down behavior could put focus back in Soup during the click.

## Fix

`createSplitFocusTracker` ignores focus events within the debounce interval plus 50 ms after an active split change. `EntityWithEverything.tsx` prevents the row's default mouse-down focus change while leaving click navigation in place.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
