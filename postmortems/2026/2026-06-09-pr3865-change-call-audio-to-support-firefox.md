---
pr: 3865
title: "fix(calls): change call audio to support firefox"
date: 2026-06-09
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingVideo.test.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingVideo.tsx"
  - "js/app/vitest.config.ts"
  - "rust/cloud-storage/call/src/outbound/livekit_rtc_client.rs"
severity: user-facing
source: enriched
---

# fix(calls): change call audio to support firefox

[#3865](https://github.com/macro-inc/macro/pull/3865), merged 2026-06-09.

## Symptom

Call recordings could fail to play in Firefox.

## Root cause

The recording configuration used an audio codec that Firefox could not play in the recording format. `CallRecordingVideo` also lacked an explicit error view.

## Fix

Use AAC audio in `livekit_rtc_client.rs`. Update `CallRecordingVideo.tsx` to track loaded and failed playback separately, keep the native player present, and show a fallback for an unsupported format.

## How it was found

_not recorded_

## Prevention

`CallRecordingVideo.test.tsx` verifies the unsupported-format fallback while preserving the native video element.

## Prior art

None found.
