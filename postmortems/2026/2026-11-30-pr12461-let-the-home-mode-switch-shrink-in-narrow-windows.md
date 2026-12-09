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
source: enriched
---

# fix(desktop): let the Home mode switch shrink in narrow windows

[#12461](https://github.com/macro-inc/macro/pull/12461), merged 2026-11-30.

## Symptom

The Code option in the Home composer mode switch was clipped in desktop windows 420 pixels wide or narrower.

## Root cause

A non-shrinking wrapper held the fixed-width mode switch inside a container with hidden overflow.

## Fix

`NewChatPage.tsx` lets the wrapper shrink and constrains the tabs to the row width. The options share available space and truncate their labels if needed.

## How it was found

Native desktop reproduction at 420 and 380 pixels showed clipping and a missed click at the narrower width.

## Prevention

No new regression test added.

## Prior art

None found.
