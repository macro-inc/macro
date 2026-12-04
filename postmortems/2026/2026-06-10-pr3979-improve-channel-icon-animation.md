---
pr: 3979
title: "fix(icon): improve channel icon animation"
date: 2026-06-10
area: "icon"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-mobile-create-button.tsx"
  - "js/app/packages/icon/animation.ts"
  - "js/app/packages/icon/wide-channel.tsx"
severity: user-facing
source: enriched
---

# fix(icon): improve channel icon animation

[#3979](https://github.com/macro-inc/macro/pull/3979), merged 2026-06-10.

## Symptom

The mobile channel icon could leave its animation state before the expand animation finished.

## Root cause

`MobileDock.tsx` and the mobile create button used 500 ms timers, shorter than the channel icon's 625 ms animation.

## Fix

Both tap targets import a shared 625 ms pulse duration from `icon/animation.ts`. The timeout covers the full channel animation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
