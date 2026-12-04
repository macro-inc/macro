---
pr: 12461
title: "fix(desktop): let the Home mode switch shrink in narrow windows"
date: 2026-11-30
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): let the Home mode switch shrink in narrow windows

[#12461](https://github.com/macro-inc/macro/pull/12461), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-55: Home composer mode switch clips the Code option in windows 420px wide or narrower

## Fix

The Home mode switch had a fixed 288px width inside a wrapper that could not shrink, so the drawer's overflow-hidden container cut off Code in narrow windows. In the Home layout the wrapper can now shrink (`min-w-0`) and the track tabs are capped at the row's width (`max-w-full`), so the three options share the space that is left, with labels ending in an ellipsis.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-55/evidence/after/run.log`: same repro. At 1440/480px all three options are 96px as before, at 420px each is 84px, and at 380px each is 71px. None is clipped and a click at each center hits it; exit 0.
- **Checks:** `just check`, `bun run test --project app src/features/agents-view src/features/home` (65 files, 567 tests), `bun run check` in `apps/web`

## Prior art

_not recorded_
