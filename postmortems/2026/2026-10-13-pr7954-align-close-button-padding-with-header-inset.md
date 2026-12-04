---
pr: 7954
title: "fix(split-layout): align close button padding with header inset"
date: 2026-10-13
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
severity: user-facing
source: backfilled
---

# fix(split-layout): align close button padding with header inset

[#7954](https://github.com/macro-inc/macro/pull/7954), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adjusts the left padding of the close button wrapper in the split header to properly center the 24px close button with consistent 12px insets from both the left and top edges of the 48px header.

**Changes:**
- **SplitHeader.tsx**: Changed `not-touch:pl-[5px]` to `not-touch:pl-1` (4px) on the close button wrapper, with an added comment explaining that `pl-1` plus the wrapper's `pl-2` insets the button 12px from the left
- **ViewShell.tsx**: Changed `not-touch:pl-[13px]` to `not-touch:pl-3` (12px) on the TopBar to maintain consistent spacing

These changes ensure the close button maintains symmetrical padding relative to the header dimensions.

https://claude.ai/code/session_01VQpzR2zC2VptiX82ysHTYs

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
