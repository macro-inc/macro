---
pr: 10373
title: "fix(calls): prevent rejoin from starting another session"
date: 2026-11-13
area: "calls"
crates:
  - "call"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-call/AGENTS.md"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingBody.test.tsx"
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingBody.tsx"
  - "apps/web/src/features/block-call/component/use-call-again.test.ts"
  - "apps/web/src/features/block-call/component/use-call-again.ts"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/channel/Call/ChannelCallAutoJoin.tsx"
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/discussion/CallRootLine.tsx"
  - "apps/web/src/features/channel/Call/join-channel-call.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/tests/callkit-answered-recovery.test.ts"
  - "apps/web/src/features/channel/Call/tests/channel-call-auto-join.test.tsx"
  - "apps/web/src/features/channel/Call/tests/join-channel-call.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/tests/use-call.test.ts"
  - "apps/web/src/features/channel/Call/use-call.ts"
  - "apps/web/src/features/channel/Call/use-callkit.ts"
  - "apps/web/src/features/channel/Call/use-start-channel-call.tsx"
  - "apps/web/src/features/channel/Channel/ActiveCallMessage.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/link.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/channels-view/live-calls-sidebar.tsx"
  - "apps/web/src/features/next-soup/soup-view/NewCallButton.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/NewCallButton.tsx"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/service-clients/service-call/client.test.ts"
  - "apps/web/src/lib/service-clients/service-call/client.ts"
  - "crates/call/AGENTS.md"
  - "crates/call/src/inbound/axum_router.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): prevent rejoin from starting another session

[#10373](https://github.com/macro-inc/macro/pull/10373), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Join and recovery requested a token through the channel's get-or-create API. If the selected call ended before that request, joining silently started another session and added another call-history entry.

## Fix

Join targets one live call ID and never falls back to creation. Only explicit Start and Call again actions can create a session. Last-participant archival remains unchanged. A retry waits for a timed-out Start's original response; if the response was lost, it can only look up and join an existing call.

```
Join / notification / recovery → selected call ID → join or report ended
Start / Call again             → channel         → get or create
```

Deploy the backend change before the frontend. An older backend can reject a human join while the programmatic-call flag is off; the frontend deliberately does not fall back to get-or-create.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-call/component/CallRecording/CallRecordingBody.test.tsx`
- `apps/web/src/features/block-call/component/use-call-again.test.ts`
- `apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts`
- `apps/web/src/features/channel/Call/tests/callkit-answered-recovery.test.ts`
- `apps/web/src/features/channel/Call/tests/channel-call-auto-join.test.tsx`
- `apps/web/src/features/channel/Call/tests/join-channel-call.test.ts`
- `apps/web/src/features/channel/Call/tests/native-call-lifecycle.test.ts`
- `apps/web/src/features/channel/Call/tests/use-call.test.ts`
- `apps/web/src/features/next-soup/soup-view/NewCallButton.test.tsx`
- `apps/web/src/lib/service-clients/service-call/client.test.ts`

## Prior art

_not recorded_
