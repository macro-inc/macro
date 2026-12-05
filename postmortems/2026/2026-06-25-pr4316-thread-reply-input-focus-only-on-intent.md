---
pr: 4316
title: "fix(channels): thread reply input focus only on intent"
date: 2026-06-25
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/thread-manager.ts"
  - "js/app/packages/channel/Input/ChannelInput.tsx"
  - "js/app/packages/channel/Input/types.ts"
  - "js/app/packages/channel/StandaloneThread/EditableThread.tsx"
  - "js/app/packages/channel/StandaloneThread/Replies.tsx"
  - "js/app/packages/channel/StandaloneThread/Root.tsx"
  - "js/app/packages/channel/StandaloneThread/context.ts"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyInput.tsx"
  - "js/app/packages/channel/Thread/focus-request.ts"
  - "js/app/packages/channel/Thread/types.ts"
severity: user-facing
source: enriched
---

# fix(channels): thread reply input focus only on intent

[#4316](https://github.com/macro-inc/macro/pull/4316), merged 2026-06-25.

## Symptom

Scrolling the virtualized channel or restoring its history could focus a reply input unexpectedly.

## Root cause

Reply inputs took focus as a side effect of mounting, including mounts triggered by virtualization.

## Fix

`Channel.tsx` requests focus through the thread's reply focus request when the user invokes Reply. `thread-manager.ts` provides that request per thread, and the input can restore snapshots without focusing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
