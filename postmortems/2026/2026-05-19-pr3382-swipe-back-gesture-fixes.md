---
pr: 3382
title: "fix(mobile): swipe back gesture fixes"
date: 2026-05-19
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/mobile/MobileSwipeBackContainer.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): swipe back gesture fixes

[#3382](https://github.com/macro-inc/macro/pull/3382), merged 2026-05-19.

## Symptom

The mobile back gesture could start from an interactive control.

## Root cause

The swipe start handler accepted touches originating on buttons and links. The gesture
rendering condition also checked the animation accessor itself without calling it.

## Fix

`js/app/packages/app/component/split-layout/mobile/MobileSwipeBackContainer.tsx` ignores
gesture starts on buttons, anchors, and button roles. It reads the current animation
state through `isAnimatingOut()`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
