---
pr: 10357
title: "fix(channels): stop sidebar rows from stacking after a navigation"
date: 2026-11-12
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.tsx"
severity: user-facing
source: enriched
---

# fix(channels): stop sidebar rows from stacking after a navigation

[#10357](https://github.com/macro-inc/macro/pull/10357), merged 2026-11-12.

## Symptom

After navigation and list reordering, rows in the Chat sidebar could be drawn on top of one another.

## Root cause

During a Solid transition the virtualizer received new row keys before the DOM updated. A resize applied by index could cache a measurement under the wrong key.

## Fix

Check the measured element's data key against the virtualizer's current key in `ChannelRailVirtualizer.tsx`. Preserve the current key's size on mismatch and remeasure the row once its key and index agree.

## How it was found

_not recorded_

## Prevention

Add stale measurement coverage in `features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts`.

## Prior art

None found.
