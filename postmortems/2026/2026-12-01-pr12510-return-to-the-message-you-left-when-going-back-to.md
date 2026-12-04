---
pr: 12510
title: "fix(channels): return to the message you left when going back to a channel"
date: 2026-12-01
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/fixture.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/thread-list.browser.e2e.ts"
  - "apps/web/src/features/channel/Channel/create-target-message-controller.ts"
  - "apps/web/src/features/channel/Channel/history-restore.ts"
  - "apps/web/src/features/channel/Channel/scroll-anchor.ts"
  - "apps/web/src/features/channel/Channel/target-message.ts"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
  - "apps/web/src/features/channel/Channel/tests/create-target-message-controller.test.ts"
  - "apps/web/src/features/channel/Channel/tests/scroll-anchor.test.ts"
  - "apps/web/src/features/channel/Channel/tests/target-message.test.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): return to the message you left when going back to a channel

[#12510](https://github.com/macro-inc/macro/pull/12510), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Going back to a channel should return to the message you were reading.

## Fix

On Back/Forward with a captured position, both channel hosts (the channel split's adapter and `ChannelDetail`, the Chat view and preview conversation host, keyed by channel) restore that position through a shared `historyRestoreSnapshot` instead of the history entry's original message target. The scroll snapshot anchors on the first visible message (or the nearest one when none is in view), and a restore whose cached window lost that message loads around it (no highlight, no notification acknowledgement) and puts it back at the same offset.

## How it was found

_not recorded_

## Prevention

- Unit tests: both hosts' hydration decision (Back/Forward vs fresh open, with and without captured state; `ChannelDetail` ignores a position captured in another conversation and still follows a later target change), Back between two entries of one channel not retargeting, the nearest-message anchor pick, the restore window choice (`prepareUntargetedChannelWindow`), the target machine's `restore-positioned` promotion, and that a restore never highlights or acknowledges notifications.
- Browser test: the backend-free ThreadList suite reopens a snapshot on a window loaded around the anchor message and checks the message lands at the same offset (fails without the fix); all five cases pass.
- `bun run test src/features/channel src/features/block-channel src/features/channels-view`, `bun run type-check` and `just check` pass.

## Prior art

_not recorded_
