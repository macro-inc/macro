---
pr: 2476
title: "fix[ios]: drawers fit content"
date: 2026-04-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/channel/Mobile/ActionDrawer.tsx"
severity: user-facing
source: enriched
---

# fix[ios]: drawers fit content

[#2476](https://github.com/macro-inc/macro/pull/2476), merged 2026-04-09.

## Symptom

Short iOS drawers occupied a fixed 80% of the viewport even when their content needed less space.

## Root cause

The shared content in `MobileDrawer.tsx` used fixed height utilities with and without the keyboard.

## Fix

Apply maximum heights and allow vertical scrolling with the keyboard open. Keep an explicit full-height drawer for filters and for the channel action drawer while emoji search is active.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
