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
source: backfilled
---

# fix(channels): thread reply input focus only on intent

[#4316](https://github.com/macro-inc/macro/pull/4316), merged 2026-06-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Thread reply inputs were focused automatically on mount. This caused problematic behavior while scrolling the virtualized list—every time a reply input was mounted it would steal focus. This has caused centuries of havoc on mobile. Additionally created strange behavior on channel history restoration.

Now, thread reply inputs focus only when user express focus intent, via the `onReply` message action.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
