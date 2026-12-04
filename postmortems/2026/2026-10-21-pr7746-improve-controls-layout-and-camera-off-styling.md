---
pr: 7746
title: "fix(calls): improve controls layout and camera-off styling"
date: 2026-10-21
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallControls/CallControlBar.tsx"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/ParticipantAvatarBackground.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(calls): improve controls layout and camera-off styling

[#7746](https://github.com/macro-inc/macro/pull/7746), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Center call controls beneath participants with discussion open, join icon/caret buttons with dividers while preserving behavior, and add subtle avatar-color gradients to camera-off tiles.

Validation: Biome and diff checks passed. Tests/browser verification blocked by missing frontend dependencies; full `just check` blocked by NixOS tool compatibility.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
