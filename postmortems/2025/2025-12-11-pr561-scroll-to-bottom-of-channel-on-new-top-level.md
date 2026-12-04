---
pr: 561
title: "fix: scroll to bottom of channel on new top level message"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: scroll to bottom of channel on new top level message

[#561](https://github.com/macro-inc/macro/pull/561), merged 2025-12-11.

## Symptom

Posting a new top-level channel message could leave the list above the bottom even when the reader was already near it.

## Root cause

The scroll effect in `MessageList.tsx` watched the last message's reaction state and reply count. A new top-level message could leave both values unchanged.

## Fix

`MessageList` now tracks the last top-level message's thread as a dependency alongside its reply count and reaction state. The effect still scrolls only when the reader is near the bottom.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#533](https://github.com/macro-inc/macro/pull/533): Earlier fix for scroll jumping in the channel message list.
