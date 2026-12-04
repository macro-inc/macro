---
pr: 5239
title: "Fix root font sizing on desktop Safari"
date: 2026-07-28
area: "unknown"
crates:
  - "web"
paths:
  - "apps/web/src/index.css"
severity: user-facing
source: backfilled
---

# Fix root font sizing on desktop Safari

[#5239](https://github.com/macro-inc/macro/pull/5239), merged 2026-07-28.

## Symptom

The `-apple-system-body` keyword resolves differently across platforms:
- On iOS/iPadOS: Opts into Dynamic Type, respecting user accessibility text-size settings
- On desktop Safari: Resolves to macOS system body size (~13px) instead of the browser default 16px, causing all rem-based dimensions to shrink and making the app appear zoomed out compared to Chrome

## Root cause

_not recorded_

## Fix

Moved the `-apple-system-body` font declaration to a touch-device-only media query to prevent desktop Safari from rendering the app at an incorrect zoom level.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
