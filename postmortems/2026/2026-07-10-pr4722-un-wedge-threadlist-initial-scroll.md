---
pr: 4722
title: "fix(channel): un-wedge ThreadList initial scroll"
date: 2026-07-10
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/ThreadList.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): un-wedge ThreadList initial scroll

[#4722](https://github.com/macro-inc/macro/pull/4722), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ThreadList's initial scroll could wedge permanently: the position validation compared the top-of-viewport item index to the target within ±5, which always fails for targets near the end of the list (the last message cannot be centered), and the resulting retry emits no scroll events when it lands where the list already rests — so `didInitialScroll` stayed false for the life of the mount, silently blocking target-message navigation, scroll pagination, and goToLatest. Preview-pane mounts made this near-deterministic by firing the initial scroll against a zero-height viewport. Three fixes: complete the retry when it moves nothing, validate by target visibility instead of index distance, and defer the initial scroll until the viewport is measured.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
