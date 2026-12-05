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
source: enriched
---

# fix: video recording playback

[#4876](https://github.com/macro-inc/macro/pull/4876), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

`CallRecordingVideo` did not explicitly preload metadata or call `load()` on mount.

## Fix

Add `preload="metadata"` and call `load()` on the stored video element in `CallRecordingVideo.tsx`. Continue forwarding the element to the caller's ref callback.

## How it was found

_not recorded_

## Prevention

`CallRecordingVideo.test.tsx` checks that `load()` runs once and that `preload` is `metadata`.

## Prior art

- [#4869](https://github.com/macro-inc/macro/pull/4869): updated the call recording video view used by this playback fix.
