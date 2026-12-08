---
pr: 7188
title: "fix(calls): wait for each device permission before the next"
date: 2026-09-29
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/primitives/meeting-media.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-media.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(calls): wait for each device permission before the next

[#7188](https://github.com/macro-inc/macro/pull/7188), merged 2026-09-29.

## Symptom

Call setup could queue camera and microphone permission prompts together.

## Root cause

The setup requested both devices in one `getUserMedia` call.

## Fix

In `meetings/primitives/meeting-media.ts`, setup waits for the microphone prompt before requesting the camera. A denial still advances the sequence and disposal rejects late capture results.

## How it was found

_not recorded_

## Prevention

`meeting-media.test.ts` checks sequential prompts and previews limited to enabled devices.

## Prior art

None found.
