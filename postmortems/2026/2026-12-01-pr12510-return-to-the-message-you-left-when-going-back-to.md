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
source: enriched
---

# fix(channels): return to the message you left when going back to a channel

[#12510](https://github.com/macro-inc/macro/pull/12510), merged 2026-12-01.

## Symptom

Returning to a channel could jump to the message that originally opened it instead of the position the user left.

## Root cause

`NewChannelBlockAdapter.tsx` ignored a saved snapshot when the entry still carried an initial message or thread target. `ChannelDetail` did not capture a position, and an absolute offset could outlive its loaded window.

## Fix

The channel hosts prefer a shared history snapshot on Back and Forward. It anchors the position to a message and offset, and loads around a missing anchor without highlighting or acknowledging it.

## How it was found

A screen recording showed Back returning to the original mention target instead of the message being read.

## Prevention

`apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx` and the channel detail, scroll-anchor, and thread-list browser tests cover captured position and restoration.

## Prior art

None found.
