---
pr: 8822
title: "fix(canvas): make trackpad pinch zoom match the Figma viewer"
date: 2026-10-26
area: "canvas"
crates:
  - "graphics"
paths:
  - "packages/graphics/src/browser/index.ts"
severity: user-facing
source: enriched
---

# fix(canvas): make trackpad pinch zoom match the Figma viewer

[#8822](https://github.com/macro-inc/macro/pull/8822), merged 2026-10-26.

## Symptom

Trackpad pinch zoom on Canvas felt slow, flattened faster gestures, and did not handle WebKit gesture events.

## Root cause

`packages/graphics/src/browser/index.ts` used a low wheel zoom multiplier and cap, and only listened for the wheel form of trackpad pinch.

## Fix

Canvas matches the Figma viewer's zoom multiplier and cap. It handles WebKit's running gesture scale as an additional pinch input.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
