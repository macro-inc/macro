---
pr: 4722
title: "fix(channel): un-wedge ThreadList initial scroll"
date: 2026-07-10
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/ThreadList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): un-wedge ThreadList initial scroll

[#4722](https://github.com/macro-inc/macro/pull/4722), merged 2026-07-10.

## Symptom

Channel target navigation, scroll pagination, and Go to Latest could stay disabled after the thread list mounted.

## Root cause

In `ThreadList.tsx`, initial-scroll validation compared the top row index with the target index. Near the end of the list this could fail even when the target was visible, and a no-op retry emitted no event to resolve `didInitialScroll`.

## Fix

The list waits for a measured viewport, validates target visibility, and completes a retry if it moves nothing. Those cases now release the actions gated on initial scrolling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
