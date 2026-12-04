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
source: backfilled
---

# fix(new-channels): scroll jankyness, thread stability improvements

[#2110](https://github.com/macro-inc/macro/pull/2110), merged 2026-03-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Introduces explcit user scroll / navigation intent tracking to prevent virtualizer internal scroll from triggering paginated shifts / prepends. Pagination should onlcy occur as a direct result of user behavior.
- Stabilize ThreadList by properly suspending fetching thread replies.
- DebuSuspense to debug suspense issues in new channels

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/channel/Channel/tests/create-target-message-controller.test.ts`
- `js/app/packages/channel/Channel/tests/thread-list-scroll.test.ts`

## Prior art

_not recorded_
