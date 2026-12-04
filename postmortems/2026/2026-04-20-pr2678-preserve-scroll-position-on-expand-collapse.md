---
pr: 2678
title: "fix(list): preserve scroll position on expand/collapse"
date: 2026-04-20
area: "list"
crates: []
paths:
  - "js/app/packages/entity/src/components/CollapsibleList.tsx"
severity: user-facing
source: backfilled
---

# fix(list): preserve scroll position on expand/collapse

[#2678](https://github.com/macro-inc/macro/pull/2678), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `CollapsibleList.collapse` was manually shifting `scrollContainer.scrollTop` by `heightBefore - heightAfter`, which fought virtua's built-in scroll anchoring (`ACTION_ITEM_RESIZE` + `overflow-anchor: none`) and caused the viewport to drift across expand/collapse cycles.
- Removed the manual shift and the now-unused `getScrollParent`/`toggleRef` plumbing. Expand and collapse are now a single `toggle` handler; virtua handles the scroll anchoring.
- Verified in Chrome DevTools against a search result with 27 content hits (~1080px height swing): entity stays pinned at the same viewport Y and `scrollTop` stays stable across 5 cycles, both at `scrollTop=0` and mid-scroll.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
