---
pr: 6019
title: "fix(channels): fix thread styling for StandaloneThreads"
date: 2026-08-28
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/StandaloneThread/EditableThread.tsx"
  - "apps/web/src/features/channel/StandaloneThread/ParentMessage.tsx"
  - "apps/web/src/features/channel/StandaloneThread/Replies.tsx"
  - "apps/web/src/features/channel/StandaloneThread/Root.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/Thread.ts"
  - "apps/web/src/features/channel/Thread/ThreadRepliesBridgeRail.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyInput.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyRail.tsx"
  - "apps/web/src/features/channel/Thread/tests/thread-reply-rail.test.tsx"
severity: user-facing
source: enriched
---

# fix(channels): fix thread styling for StandaloneThreads

[#6019](https://github.com/macro-inc/macro/pull/6019), merged 2026-08-28.

## Symptom

The standalone channel thread reply composer did not align with the thread rail.

## Root cause

The standalone reply input did not use the channel's reply input offset.

## Fix

Apply `channelReplyInputOffsetX` in `apps/web/src/features/channel/StandaloneThread/EditableThread.tsx`. Use the shared geometry for the standalone thread.

## How it was found

_not recorded_

## Prevention

Update geometry coverage in `apps/web/src/features/channel/Thread/tests/thread-reply-rail.test.tsx`.

## Prior art

None found.
