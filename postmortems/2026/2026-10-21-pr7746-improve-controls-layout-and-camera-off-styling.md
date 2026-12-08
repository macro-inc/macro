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
source: enriched
---

# fix(calls): improve controls layout and camera-off styling

[#7746](https://github.com/macro-inc/macro/pull/7746), merged 2026-10-21.

## Symptom

The call controls did not stay centered beneath the participant area when discussion opened.

## Root cause

The call overlay layout did not center its control group in the participant region.

## Fix

`CallOverlay.tsx` centers controls under the tiles. `CallControlBar.tsx` joins action and caret buttons with dividers, and `ParticipantAvatarBackground.tsx` adds a profile-image color gradient to camera-off tiles.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
