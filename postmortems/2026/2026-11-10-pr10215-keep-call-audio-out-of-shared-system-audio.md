---
pr: 10215
title: "fix(calls): keep call audio out of shared system audio"
date: 2026-11-10
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
severity: user-facing
source: backfilled
---

# fix(calls): keep call audio out of shared system audio

[#10215](https://github.com/macro-inc/macro/pull/10215), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Sharing a screen with system audio (Chromium on Windows and ChromeOS) also captured the call's own playback, so participants heard themselves echoed back through the share.

## Fix

Screen-share audio capture now sets `restrictOwnAudio`, which tells the browser to exclude audio played by the Macro page itself. Other system and tab audio is still shared. Browsers that don't support the constraint ignore it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
