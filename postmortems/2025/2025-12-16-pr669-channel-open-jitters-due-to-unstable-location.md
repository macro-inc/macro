---
pr: 669
title: "fix: channel open jitters due to unstable location"
date: 2025-12-16
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/core/block.ts"
  - "js/app/packages/macro-entity/src/queries/search.ts"
  - "js/app/packages/macro-entity/src/types/search.ts"
severity: user-facing
source: enriched
---

# fix: channel open jitters due to unstable location

[#669](https://github.com/macro-inc/macro/pull/669), merged 2025-12-16.

## Symptom

Opening a channel at a message from Soup could cause the viewport to jitter.

## Root cause

In `UnifiedListView.tsx`, the channel opened before the selected message location was sent through the block handle. In `MessageList.tsx`, `scrollToBottomOrTarget` also ran through a debounce.

## Fix

Soup now passes the message and thread as block props at creation. `Channel.tsx` gives that target priority over the URL, and `MessageList.tsx` removes the debounce from the scroll helper and makes the list ref reactive.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#533](https://github.com/macro-inc/macro/pull/533): Added initial channel targets from URL parameters.
