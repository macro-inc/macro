---
pr: 672
title: "fix(channel): duplicate thread messages and sending messages not updating list"
date: 2025-12-16
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/signal/channel.ts"
  - "js/app/packages/queries/channel/channel.ts"
severity: user-facing
source: enriched
---

# fix(channel): duplicate thread messages and sending messages not updating list

[#672](https://github.com/macro-inc/macro/pull/672), merged 2025-12-16.

## Symptom

Channel threads could show duplicate messages, and the channel query could stay stale
after a send.

## Root cause

`Channel.tsx` passed query message data into the rendered channel while sends updated
the channel store. `sendMessage` did not invalidate the per-channel query.

## Fix

`js/app/packages/block-channel/component/Channel.tsx` now reads messages from the
channel store. `js/app/packages/block-channel/signal/channel.ts` invalidates the channel
query after sending via `invalidateChannelWithID` in
`js/app/packages/queries/channel/channel.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
