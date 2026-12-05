---
pr: 4869
title: "fix(calls): call video recording view"
date: 2026-07-15
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.test.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.tsx"
severity: user-facing
source: enriched
---

# fix(calls): call video recording view

[#4869](https://github.com/macro-inc/macro/pull/4869), merged 2026-07-15.

## Symptom

Call recording playback could fail when the video response did not include CORS headers.

## Root cause

`CallRecordingVideo` set `crossorigin="anonymous"`, causing the browser to require CORS for playback.

## Fix

`CallRecordingVideo.tsx` removes the `crossorigin` attribute so normal video loading can proceed without the CORS requirement. The unsupported-format fallback stays available.

## How it was found

_not recorded_

## Prevention

`CallRecordingVideo.test.tsx` checks the unsupported-format fallback and asserts that `crossorigin` is absent.

## Prior art

None found.
