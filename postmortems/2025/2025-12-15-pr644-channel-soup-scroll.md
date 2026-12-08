---
pr: 644
title: "fix: channel soup scroll"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: channel soup scroll

[#644](https://github.com/macro-inc/macro/pull/644), merged 2025-12-15.

## Symptom

Opening another split reset an existing channel's scroll position. Jumping to a message from a notification could fail to flash the target.

## Root cause

Channel data reconciliation unset the virtualizer's scroll state when a split was added. `UnifiedListView.tsx` passed literal message and thread keys to channel navigation, and the highlight in `MessageList.tsx` depended on a deferred target element.

## Fix

Pass the keys from `CHANNEL_PARAMS` when navigating to a message. Activate the target highlight in the message jump handler and restore the previous end index in a microtask when the split count increases.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
