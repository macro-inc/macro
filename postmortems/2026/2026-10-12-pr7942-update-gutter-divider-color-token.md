---
pr: 7942
title: "fix(resize): update gutter divider color token"
date: 2026-10-12
area: "resize"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/Resize/Resize.tsx"
severity: user-facing
source: backfilled
---

# fix(resize): update gutter divider color token

[#7942](https://github.com/macro-inc/macro/pull/7942), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update the gutter divider color in the Resize component to use the correct design token.

**Changes:**
- Changed gutter divider border color from `border-edge-muted` to `border-edge-frame` in the Resize component

**Details:**
The gutter divider styling now uses `border-edge-frame` instead of `border-edge-muted`, which better aligns with the intended visual hierarchy for frame boundaries in the resize component.

https://claude.ai/code/session_01KPV7GED9sju5AB2cwpe5oX

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
