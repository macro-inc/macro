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
source: backfilled
---

# fix(calls): make leaving a call final and clean up stranded calls

[#8500](https://github.com/macro-inc/macro/pull/8500), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

On iOS, leaving a call sometimes doesn't stick. A while later the call PiP is
still on screen. Tapping it opens a drawer whose **Leave** does nothing, and
only a force-quit clears it.

Evidence from the 2026-10-21 incident, a 1:1 DM call (PostHog `call_action`
events; Datadog server and client spans):

```
19:32:59  join_clicked → joined
19:33:37  left        server DELETE 200
19:35:29  joined      ← no tap
19:36:02  left
19:36:05  joined      ← no tap, 3s after leaving
19:36:09  left        server DELETE 200
19:36:42  joined      ← no tap
19:36:54  left
19:40:24  the other participant leaves; the call ends server-side
20:03:28  server reports no call in the channel
~20:05    phone still shows the call; Leave is dead; force-quit at 20:06
```

The rejoins completed without a token request. That only happens when the
native layer still reports a live call in that channel. Three defects
combined:

- **JS lifecycle:** after the user left a call, a native snapshot could still
  report it. While the old server leave settled, that snapshot was restored; once
  idle, it was adopted. Either way, Leave bounced back.
- **Native iOS:**
  - The drawer's End did nothing once the session had no call.
  - PiP re-armed on every trip to the background without checking for a call,
    and could outlive teardown.
  - Restoring PiP always expanded the drawer.
  - Late room and camera callbacks re-presented the drawer.
  - A connect that finished after its room was replaced stayed connected, with
    nothing holding it.
- **Server:** LiveKit recreates a deleted room when a still-valid 6h token
  connects (e.g. a stale VoIP answer). Macro never tracked or cleaned up such
  rooms, and Leave on them returned 404 without touching LiveKit.

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/8500)._

## Fix

```
before: Leave → server DELETE → native still reports call X → restore/adopt X → joined
after:  Leave → mark X ended → native still reports X → end X natively (≤2×) → idle
                                Join tapped in X's channel → X allowed back in
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts`
- `apps/web/src/features/channel/Call/tests/callkit-answered-recovery.test.ts`
- `apps/web/src/features/channel/Call/tests/native-call-lifecycle.test.ts`

## Prior art

_not recorded_
