---
pr: 13439
title: "fix(calls): put a call back to stopped when its recording resume fails"
date: 2026-12-03
area: "calls"
crates:
  - "call"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-call/browser-test/fixture.tsx"
  - "apps/web/src/features/block-call/browser-test/recording-parts.browser.e2e.ts"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingBody.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingRoot.tsx"
  - "apps/web/src/features/block-call/core/recording-parts.test.ts"
  - "apps/web/src/features/block-call/core/recording-parts.ts"
  - "apps/web/src/features/block-call/primitives/recording-download.ts"
  - "apps/web/src/features/block-call/primitives/recording-timeline.ts"
  - "apps/web/src/features/block-call/queries/recording-download.ts"
  - "apps/web/src/features/block-call/views/CallDetailView.tsx"
  - "apps/web/src/features/block-call/views/shared/call-recording-header-parts.tsx"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/components/RecordingChangeDialog.tsx"
  - "apps/web/src/features/channel/Call/components/RecordingIndicator.tsx"
  - "apps/web/src/features/channel/Call/components/StopRecordingDialog.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-overlay-state.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-overlay.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/resume-recording.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/primitives/create-call-recording.ts"
  - "apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx"
  - "apps/web/src/features/channel/Call/tests/create-call-recording.test.ts"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "crates/call/AGENTS.md"
  - "crates/call/src/domain/service/recording.rs"
  - "crates/call/src/domain/service/test.rs"
  - "crates/call/src/domain/service/test/channel_startup.rs"
  - "crates/call/src/domain/service/test/recording.rs"
  - "crates/call/src/inbound/axum_router.rs"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: enriched
---

# fix(calls): put a call back to stopped when its recording resume fails

[#13439](https://github.com/macro-inc/macro/pull/13439), merged 2026-12-03.

## Symptom

If resuming a call recording failed after the announcement, participants still saw Recording and the owner could not retry.

## Root cause

`resume_held` committed the new part and announced recording before starting the recorder and transcription agent. Later failures returned without restoring stopped state.

## Fix

Run the stop cleanup and notification sequence when resume startup or its announcement fails. Let room events and metadata drive the web status after errors so Resume becomes available again. Take the recording lease during startup transcription dispatch.

## How it was found

A review of `resume_held` identified the ordering and its effect on the owner's available action.

## Prevention

`crates/call/src/domain/service/test/recording.rs` covers startup failures and successful retry. `resume-recording.browser.e2e.ts` covers restoration of the Resume control.

## Prior art

None found.
