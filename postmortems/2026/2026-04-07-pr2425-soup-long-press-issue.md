---
pr: 2425
title: "fix: soup long press issue"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix: soup long press issue

[#2425](https://github.com/macro-inc/macro/pull/2425), merged 2026-04-07.

## Symptom

Long-pressing a Soup row could select text on mobile.

## Root cause

The list container in `SoupViewList` did not disable selection on its descendants.

## Fix

`soup-view.tsx` adds `no-select-children`. `MobileDrawer.tsx` sets the drawer's default breakpoint to 0.8.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
