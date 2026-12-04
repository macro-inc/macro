---
pr: 4557
title: "fix(calls): call noise cancellation"
date: 2026-07-07
area: "calls"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/app-events.ts"
  - "js/app/packages/channel/Call/CallContext.tsx"
  - "js/app/packages/channel/Call/LivekitJsCallController.ts"
  - "js/app/packages/channel/Call/call-audio-receiver-stats.ts"
  - "rust/cloud-storage/documents/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(calls): call noise cancellation

[#4557](https://github.com/macro-inc/macro/pull/4557), merged 2026-07-07.

## Symptom

Users heard muddled or garbled voices on calls.

## Root cause

The browser capture constraints in `CallContext.tsx` enabled both noise suppression and voice isolation and disabled automatic gain control, weakening quiet speech.

## Fix

Use voice isolation only when browser noise suppression is unavailable and reenable gain control outside the dedicated filter mode. Collect capture-constraint and receiver statistics through the call controller to help diagnose remaining problems.

## How it was found

User reports prompted inspection of the playback, transcription, recording, and microphone capture paths.

## Prevention

No new regression test added.

## Prior art

- [#2553](https://github.com/macro-inc/macro/pull/2553): It addressed noise-suppression state when the call microphone changes.
