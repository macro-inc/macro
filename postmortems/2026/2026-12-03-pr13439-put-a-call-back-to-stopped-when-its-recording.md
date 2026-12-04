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
source: backfilled
---

# fix(calls): put a call back to stopped when its recording resume fails

[#13439](https://github.com/macro-inc/macro/pull/13439), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7314 follow-up: a resume that failed after its announcement left every pill on Recording with nothing recording and no way for the owner to retry.

## Fix

When the announcement, the recorder or the transcription agent fails to start, the resume now puts the call back to stopped with the stop's own steps (closes the part, stops whatever started, tells the room and participants), so the owner's pill offers Resume again; the web lets room metadata and events decide the status after an error. Also: Resume asks to confirm like Stop, the record page downloads the part that plays, the start-up transcription dispatch takes the recording lease so an early stop/resume can't leave two agents, a resume reads "Recording resumed" briefly, a stop or resume between token and connect is no longer missed, and part 0 falls back to the call's own file.

## How it was found

_not recorded_

## Prevention

- Domain tests: egress start fails, agent dispatch fails, announcement fails; each puts the call back to stopped, announces it, and a following resume succeeds and attaches part 2. Start-up dispatch tests for the early stop/resume race (no second agent).
- Playwright on the full call host with the fixture's `recordingResume=rollback` (resumed announced, then the request fails): the owner's pill ends on Resume. Resume confirm, "Recording resumed", consent re-ask; block-call fixture checks the downloaded part's file name.
- `cargo test -p call --all-features` (477) and web vitest for channel/Call, block-call, meetings, call-settings, i18n (617) run locally; `bun run type-check`; `just check`. No migration, no feature flag.

| Resume confirm (desktop) | Phone |
| --- | --- |
|  |  |

| Failed resume: back on Recording stopped (desktop) | Phone |
| --- | --- |
|  |  |

| "Recording resumed" (desktop) | Phone |
| --- | --- |
|  |  |

| Record page: download the playing part (desktop) | Phone |
| --- | --- |
|  |  |

## Prior art

_not recorded_
