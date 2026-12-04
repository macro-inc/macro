---
pr: 8500
title: "fix(calls): make leaving a call final and clean up stranded calls"
date: 2026-10-27
area: "calls"
crates:
  - "ai_tools"
  - "call"
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/ChannelCallAutoJoin.tsx"
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/tests/callkit-answered-recovery.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/use-call.ts"
  - "apps/web/src/features/channel/Call/use-callkit.ts"
  - "apps/web/src/features/channel/Channel/ActiveCallMessage.tsx"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallAudioRouteController.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallKitLog.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallKitModels.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallKitPlugin.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallPictureInPictureController.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallVideoOverlayController.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/NativeLiveKitCallSession.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/RingDeclineReporter.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/RingStatePoller.swift"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/HarnessApp.swift"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/project.yml"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/call/AGENTS.md"
  - "crates/call/src/domain/models.rs"
  - "crates/call/src/domain/ports.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/orphan_rooms.rs"
  - "crates/call/src/domain/service/test.rs"
  - "crates/call/src/domain/service/test/orphan_rooms.rs"
  - "crates/call/src/inbound/stale_call_sweeper.rs"
  - "crates/call/src/outbound/livekit_rtc_client.rs"
  - "crates/call/src/outbound/livekit_rtc_client/test.rs"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: enriched
---

# fix(calls): make leaving a call final and clean up stranded calls

[#8500](https://github.com/macro-inc/macro/pull/8500), merged 2026-10-27.

## Symptom

Leaving a call on iOS could rejoin it without another tap, leaving a picture-in-picture view that could only be cleared by force-quitting.

## Root cause

The JavaScript lifecycle could adopt a native snapshot for a call already left. Late native callbacks and stranded server rooms could keep stale state alive.

## Fix

`call-lifecycle.ts` records ended calls and bounds repeated native cleanup. The iOS teardown and callback paths suppress stale presentation, and the call service cleans up orphaned rooms.

## How it was found

Client telemetry and server spans showed successful leave requests followed by joins without a tap or token request.

## Prevention

`apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts` and its native lifecycle tests cover teardown, and `crates/call/src/domain/service/test/orphan_rooms.rs` covers cleanup.

## Prior art

None found.
