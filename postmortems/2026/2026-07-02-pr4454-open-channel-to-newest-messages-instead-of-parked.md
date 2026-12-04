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
source: backfilled
---

# fix(channel): open channel to newest messages instead of parked scroll position

[#4454](https://github.com/macro-inc/macro/pull/4454), merged 2026-07-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a channel that was already mounted (e.g. in another split, parked at an old thread from a notification click) only activated the existing split, leaving old messages on screen — reported from both soup-view and cmd-k. Adds a `reopen: 'latest'` option to `openWithSplit` that invokes a shared `goToLatest` block method; the channel block implements it by resetting any mid-history query slice and scrolling to the newest messages. Target-message opens (thread notifications, search hits) don't pass the option, and history back/forward scroll restore is untouched.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
