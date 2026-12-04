---
pr: 7209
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
source: backfilled
---

# fix(calls): wait for each device permission before the next

[#7209](https://github.com/macro-inc/macro/pull/7209), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A single getUserMedia for camera and microphone lets the browser queue both permission prompts. Request the microphone, wait until that prompt settles, then request the camera.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/meetings/primitives/meeting-media.test.ts`

## Prior art

_not recorded_
