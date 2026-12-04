---
pr: 4876
title: "fix: video recording playback"
date: 2026-07-15
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.test.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.tsx"
severity: user-facing
source: backfilled
---

# fix: video recording playback

[#4876](https://github.com/macro-inc/macro/pull/4876), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Set preload="metadata".
 - Explicitly call video.load() when the component mounts.
 - Preserve the external video ref callback.
 - Keep crossorigin="anonymous".

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.test.tsx`

## Prior art

_not recorded_
