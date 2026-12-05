---
pr: 547
title: "fix: scroll to bottom for channel new message"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: scroll to bottom for channel new message

[#547](https://github.com/macro-inc/macro/pull/547), merged 2025-12-11.

## Symptom

Sending a new channel message did not scroll the list to the bottom. A new reply to the last message could also fail to trigger scrolling.

## Root cause

In `MessageList.tsx`, the scroll effect watched a thread array rather than its reply count and only scrolled if a reaction or nonempty thread was present.

## Fix

Track the last top-level message's reply count in `lastMessageThreadCount`. On a watched reaction or count change, call `scrollToBottomOrTarget` whenever the list is near the bottom.

## How it was found

The PR body records observing the behavior when sending a message and when a user added a reply.

## Prevention

No new regression test added.

## Prior art

- [#429](https://github.com/macro-inc/macro/pull/429): It addressed delayed updates for new channel thread replies.
- [#533](https://github.com/macro-inc/macro/pull/533): It addressed scrolling behavior in the same channel message list.
