---
pr: 4993
title: "fix(channels): deeply nested thread scrolling"
date: 2026-07-18
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/playwright.config.ts"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/create-target-message-controller.ts"
  - "apps/web/src/features/channel/Channel/tests/create-target-message-controller.test.ts"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "apps/web/src/features/channel/Thread/ThreadRow.tsx"
  - "apps/web/src/features/channel/Thread/create-target-reply-navigation-controller.ts"
  - "apps/web/src/features/channel/Thread/create-target-reply-scroller.ts"
  - "apps/web/src/features/channel/Thread/index.ts"
  - "apps/web/src/features/channel/Thread/tests/create-target-reply-navigation-controller.test.ts"
  - "apps/web/src/features/channel/Thread/tests/create-target-reply-scroller.test.ts"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "apps/web/tests/e2e/fixtures/local-e2e-seed.ts"
  - "apps/web/tests/e2e/helpers/scroll-presentation.ts"
  - "apps/web/tests/e2e/local-channel-actions.spec.ts"
  - "apps/web/tests/e2e/local-channel-thread-navigation.spec.ts"
  - "tooling/seed_cli/seed/local_e2e/channel_messages.sql"
  - "tooling/seed_cli/seed/local_e2e/manifest.json"
  - "tooling/seed_cli/seed/local_e2e/reset.sql"
severity: user-facing
source: enriched
---

# fix(channels): deeply nested thread scrolling

[#4993](https://github.com/macro-inc/macro/pull/4993), merged 2026-07-18.

## Symptom

Navigating to a deeply nested channel reply could scroll inconsistently and visibly jump.

## Root cause

Target navigation scrolled the entire virtual row before positioning the nested reply, while the row could still be mounting or changing size.

## Fix

The channel keeps the pending target row mounted. `ThreadList.tsx` can position the exact element using measured coordinates, and the channel thread controller handles nested reply position after layout.

## How it was found

_not recorded_

## Prevention

`apps/web/tests/e2e/local-channel-thread-navigation.spec.ts` exercises cached and uncached navigation from search, mentions, unread items, and URLs, including mobile layouts.

## Prior art

- [#4958](https://github.com/macro-inc/macro/pull/4958): Addressed visible positioning jumps when opening channel threads.
