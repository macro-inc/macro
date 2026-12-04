---
pr: 6672
title: "fix(calls): extend recording link expiry to six hours"
date: 2026-09-20
area: "calls"
crates:
  - "document_storage_service"
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.test.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "services/document_storage_service/src/config.rs"
  - "services/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(calls): extend recording link expiry to six hours

[#6672](https://github.com/macro-inc/macro/pull/6672), merged 2026-09-20.

## Symptom

Call recording playback could fail after its link expired, and the player described the failure as a media format issue.

## Root cause

Recording links shared the 15-minute expiry, and `CallRecordingVideo.tsx` used a format-specific playback warning.

## Fix

The recording link path uses a dedicated six-hour expiry. `CallRecordingVideo.tsx` shows a general playback error with reload or download guidance.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.test.tsx` updates the expected playback warning and recovery guidance.

## Prior art

- [#4871](https://github.com/macro-inc/macro/pull/4871): Changed delivery of call recording links.
- [#4869](https://github.com/macro-inc/macro/pull/4869): Added the recording playback view.
