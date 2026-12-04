---
pr: 2110
title: "fix(new-channels): scroll jankyness, thread stability improvements"
date: 2026-03-23
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/ThreadList.tsx"
  - "js/app/packages/channel/Channel/create-channel-hotkeys.ts"
  - "js/app/packages/channel/Channel/tests/create-target-message-controller.test.ts"
  - "js/app/packages/channel/Channel/tests/thread-list-scroll.test.ts"
  - "js/app/packages/channel/DebugSuspense.tsx"
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
  - "js/app/packages/core/util/scroll-intent.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): scroll jankyness, thread stability improvements

[#2110](https://github.com/macro-inc/macro/pull/2110), merged 2026-03-23.

## Symptom

Channel scrolling could jump when the virtualizer moved, and expanded threads could destabilize the thread list while replies loaded.

## Root cause

`ThreadList.tsx` allowed scroll events from the virtualizer to count as pagination intent. Reply fetching in `ChannelThread.tsx` also affected list rendering while the request was pending.

## Fix

`ThreadList.tsx` uses explicit scroll intent, and `create-channel-hotkeys.ts` marks keyboard navigation in the matching direction. `ChannelThread.tsx` uses the reply preview while full replies load. `DebugSuspense.tsx` adds named fallbacks for diagnosing channel suspensions.

## How it was found

_not recorded_

## Prevention

`js/app/packages/channel/Channel/tests/thread-list-scroll.test.ts` updates coverage for thread list scrolling and pagination intent.

## Prior art

- [#2100](https://github.com/macro-inc/macro/pull/2100): Earlier adjustment to thread scrolling and channel navigation.
