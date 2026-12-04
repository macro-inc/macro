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
source: enriched
---

# fix(channels): open Chat sidebar search without crashing the rail

[#9835](https://github.com/macro-inc/macro/pull/9835), merged 2026-11-05.

## Symptom

Clicking Search in the sectioned Chat sidebar threw a Solid cleanup error and left search closed.

## Root cause

When a child virtualizer cleared its ref during teardown, `BrowseSection` read `outerScroll()`. That read reached a stale memo and re-entered disposal of the same keyed row list.

## Fix

Snapshot the outer scroll value only while mounting a virtualizer in `next/ExpandedChannelsRail.tsx`. Clear the handle on teardown without reading reactive state.

## How it was found

Production error tracking showed the cleanup stack on Search clicks and during section teardown.

## Prevention

Add the open-search regression in `features/channels-view/components/rail/ChannelsRail.test.tsx`.

## Prior art

None found.
