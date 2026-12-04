---
pr: 2650
title: "fix[mobile]: no back swipe gesture on web mobile"
date: 2026-04-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: no back swipe gesture on web mobile

[#2650](https://github.com/macro-inc/macro/pull/2650), merged 2026-04-17.

## Symptom

The app's split back-swipe gesture was enabled in mobile web.

## Root cause

`SplitLayoutContainer` controlled its mobile swipe layout with `isMobile()`, which also matched browser sessions.

## Fix

`js/app/packages/app/component/split-layout/SplitLayout.tsx` uses `isNativeMobilePlatform()` when creating and rendering the swipe layout. The app gesture is limited to native mobile.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
