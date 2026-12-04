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
source: backfilled
---

# fix(channels): deeply nested thread scrolling

[#4993](https://github.com/macro-inc/macro/pull/4993), merged 2026-07-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes targeted channel scrolling by positioning exact message/reply elements after virtualized layout settles, avoiding two-pass jank. Adds realistic E2E coverage for cached/uncached navigation via Cmd+K, mentions, unread items, URLs, and mobile layouts, plus deterministic seed/test infrastructure.



before: (dev) inconsitency and flakiness when navigating to deeply nested threads

https://github.com/user-attachments/assets/4dae40c0-fddb-449e-bcfd-f6e55474dc60

after: 

https://github.com/user-attachments/assets/1380be2e-1c0b-4cb4-9b9e-ff3adff884e3

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/create-target-message-controller.test.ts`
- `apps/web/src/features/channel/Thread/tests/create-target-reply-navigation-controller.test.ts`
- `apps/web/src/features/channel/Thread/tests/create-target-reply-scroller.test.ts`
- `apps/web/tests/e2e/fixtures/local-e2e-seed.ts`
- `apps/web/tests/e2e/helpers/scroll-presentation.ts`
- `apps/web/tests/e2e/local-channel-actions.spec.ts`
- `apps/web/tests/e2e/local-channel-thread-navigation.spec.ts`

## Prior art

_not recorded_
