---
pr: 550
title: "fix: scroll channel to bottom if notification has been deleted + notify user"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: scroll channel to bottom if notification has been deleted + notify user

[#550](https://github.com/macro-inc/macro/pull/550), merged 2025-12-11.

## Symptom

Opening a channel notification for a deleted message left the message list without a scroll destination or any explanation.

## Root cause

`scrollToBottomOrTarget` in `MessageList.tsx` returned immediately when the target message lookup yielded `-1`.

## Fix

A missing target now displays a failure toast and retries scrolling with `forceBottom`. The forced path takes precedence over target-message handling and also serves the Jump to latest action.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#527](https://github.com/macro-inc/macro/pull/527): Addressed navigation from Soup to a target channel message.
