---
pr: 2458
title: "fix(channels): only show icons for thread replies collapsed"
date: 2026-04-08
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Thread/ChannelThread.tsx"
severity: user-facing
source: enriched
---

# fix(channels): only show icons for thread replies collapsed

[#2458](https://github.com/macro-inc/macro/pull/2458), merged 2026-04-08.

## Symptom

The collapsed reply summary could show icons for users whose replies were already visible.

## Root cause

The `collapsedReplyUsers` calculation in `ChannelThread.tsx` passed all active replies into the user deduplicator.

## Fix

Slice off the first `DEFAULT_VISIBLE_REPLY_COUNT` replies before collecting unique users. The summary then describes the hidden replies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
