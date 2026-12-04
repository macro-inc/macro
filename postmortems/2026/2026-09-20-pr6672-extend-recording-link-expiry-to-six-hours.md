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
source: backfilled
---

# fix(calls): extend recording link expiry to six hours

[#6672](https://github.com/macro-inc/macro/pull/6672), merged 2026-09-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Give call recording links a dedicated six-hour expiry to prevent playback failures after the shared 15-minute timeout. Update the playback warning with reload guidance.

Verified player tests, Chrome, TypeScript, and `just check`. Rust service tests were blocked by a local PostgreSQL missing-file error.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-call/component/CallRecording/CallRecordingVideo.test.tsx`

## Prior art

_not recorded_
