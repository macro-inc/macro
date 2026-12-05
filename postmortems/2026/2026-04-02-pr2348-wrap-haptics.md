---
pr: 2348
title: "fix: wrap haptics"
date: 2026-04-02
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/mobile/EntityRow.tsx"
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/core/directive/touchHandler.ts"
  - "js/app/packages/core/mobile/haptics.ts"
severity: user-facing
source: enriched
---

# fix: wrap haptics

[#2348](https://github.com/macro-inc/macro/pull/2348), merged 2026-04-02.

## Symptom

Mobile UI interactions attempted native haptics outside the iOS app.

## Root cause

`EntityRow.tsx`, `MobileDock.tsx`, the soup tabs, and the touch handler called the native `impactFeedback` plugin directly.

## Fix

Route calls through `hapticImpact` in `core/mobile/haptics.ts`. The wrapper calls the plugin only in the iOS app.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
