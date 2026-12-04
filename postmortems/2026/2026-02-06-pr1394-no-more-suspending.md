---
pr: 1394
title: "fix(channel): no more suspending!"
date: 2026-02-06
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/hooks/channel.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix(channel): no more suspending!

[#1394](https://github.com/macro-inc/macro/pull/1394), merged 2026-02-06.

## Symptom

The channel block repeatedly entered its top-level Suspense fallback.

## Root cause

`ChannelContextProvider` in `hooks/channel.tsx` created `useChannelQuery` within the block's Suspense subtree.

## Fix

`BlockChannel` in `Block.tsx` creates the query outside the Suspense subtree and passes it to the provider. The top-level fallback now logs when it mounts, and `MessageList.tsx` reads thread children through accessors.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
