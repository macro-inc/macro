---
pr: 4454
title: "fix(channel): open channel to newest messages instead of parked scroll position"
date: 2026-07-02
area: "channel"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/block-channel/component/NewChannelBlockAdapter.tsx"
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/core/blockMethodRegistry.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "js/app/packages/core/component/UserTooltip.tsx"
severity: user-facing
source: enriched
---

# fix(channel): open channel to newest messages instead of parked scroll position

[#4454](https://github.com/macro-inc/macro/pull/4454), merged 2026-07-02.

## Symptom

Opening a channel from Soup or Command-K could activate an existing split still parked
on old messages.

## Root cause

The split manager reused an already mounted channel without asking the block to change
its message position.

## Fix

`js/app/packages/app/component/split-layout/layoutManager.ts` adds a latest-content
reopen option and invokes `goToLatest` on the block. The channel adapter and
`js/app/packages/channel/Channel/Channel.tsx` reset mid-history data and scroll to the
newest messages. Ordinary channel opens opt in, while message-targeted navigation keeps
its target.

## How it was found

Users reported old messages on reopen from both Soup and Command-K.

## Prevention

No new regression test added.

## Prior art

None found.
