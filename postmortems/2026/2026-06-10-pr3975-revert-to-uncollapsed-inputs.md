---
pr: 3975
title: "fix(channels): revert to uncollapsed inputs"
date: 2026-06-10
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Input/create-collapsed-input-state.ts"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: enriched
---

# fix(channels): revert to uncollapsed inputs

[#3975](https://github.com/macro-inc/macro/pull/3975), merged 2026-06-10.

## Symptom

The channel composer could start collapsed on desktop.

## Root cause

`createCollapsedInputState` returned the inverse of `isExpanded()` without checking the platform.

## Fix

`create-collapsed-input-state.ts` requires `isMobile()` for `isCollapsed` to be true. The desktop composer stays open.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
