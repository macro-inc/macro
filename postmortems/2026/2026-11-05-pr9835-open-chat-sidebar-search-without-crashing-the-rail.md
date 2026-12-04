---
pr: 9835
title: "fix(channels): open Chat sidebar search without crashing the rail"
date: 2026-11-05
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): open Chat sidebar search without crashing the rail

[#9835](https://github.com/macro-inc/macro/pull/9835), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The Search button in the sectioned Chat sidebar did nothing. Clicking it threw `Cannot read properties of null (reading '0')` (Firefox: `t.cleanups is null`) from Solid's `cleanNode`, and search stayed closed. Production error tracking shows the same stack from the Search click, and the same crash during section-list teardown since Nov 3.

## Fix

Opening search unmounts the section stack. While the section rows were disposed, each section's `ChannelRailVirtualizer` cleared its ref, and `BrowseSection`'s ref callback read `outerScroll()`. That read reached `maximumHeight` and the stale section-keys memo, so Solid reran the owner being disposed and re-entered disposal of the same `Key` row list.

```
setSearchOpen(true)
  └─ Show disposes ExpandedBrowse
       └─ Key disposes section rows
            └─ virtualizer cleanup → ref(undefined)
                 └─ outerScroll() → maximumHeight → keys()   (stale memo)
                      └─ Solid reruns the stale owner → disposes the same Key again → throws
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`

## Prior art

_not recorded_
