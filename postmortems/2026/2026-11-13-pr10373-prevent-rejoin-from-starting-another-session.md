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
source: enriched
---

# fix(calls): prevent rejoin from starting another session

[#10373](https://github.com/macro-inc/macro/pull/10373), merged 2026-11-13.

## Symptom

Joining or recovering a channel call that had ended could create a new call and a new history entry.

## Root cause

The join and retry flows used the channel's get-or-create token endpoint without binding to the selected call ID.

## Fix

The channel flows carry a call ID and request join-by-ID, which can report that the call ended. Start and Call again remain explicit creation intents, and the server permits authorized human joins through the existing endpoint.

## How it was found

_not recorded_

## Prevention

`channel/Call/tests/call-lifecycle.test.ts` and `native-call-lifecycle.test.ts` check call identity through join and recovery.

## Prior art

- [#8500](https://github.com/macro-inc/macro/pull/8500): Addressed related stale call lifecycle and leave behavior.
