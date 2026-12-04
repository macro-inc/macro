---
pr: 1955
title: "fix[new-channel]: alignment"
date: 2026-03-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/channel/Message/Layout.tsx"
  - "js/app/packages/channel/Thread/ThreadActionsFooter.tsx"
  - "js/app/packages/channel/Thread/ThreadRail.tsx"
  - "js/app/packages/channel/Thread/ThreadRepliesContainer.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyInput.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyInputConnector.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyRailDecorations.tsx"
  - "js/app/packages/channel/Thread/utils/index.ts"
  - "js/app/packages/channel/Thread/utils/thread-rail-geometry.ts"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix[new-channel]: alignment

[#1955](https://github.com/macro-inc/macro/pull/1955), merged 2026-03-16.

## Symptom

Messages and thread connectors did not align consistently in the new channel layout.

## Root cause

Message rows and thread rail geometry used a mix of fixed padding, `--body-padding`, and independently computed connector offsets.

## Fix

`index.css` defines separate horizontal message padding, regular message top padding, and vertical reply padding. `Message/Layout.tsx` and `thread-rail-geometry.ts` use those variables to align the rows and connectors. The thread rail is also layered behind the reply content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1950](https://github.com/macro-inc/macro/pull/1950): Earlier adjustment to message spacing in the new channel layout.
