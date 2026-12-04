---
pr: 788
title: "fix(channel): List is reversed for a small number of messages"
date: 2026-01-06
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): List is reversed for a small number of messages

[#788](https://github.com/macro-inc/macro/pull/788), merged 2026-01-06.

## Symptom

A channel with only a few messages displayed its message list in reverse order.

## Root cause

The `VList` in `MessageListImpl` used `fit-content` height, leading to viewport and scroll measurements that made the virtualizer detect the reversed layout incorrectly.

## Fix

Set `VList` height to 100% in `MessageList.tsx`. Add an automatic bottom margin to its inner div so short lists remain top-aligned in the reversed flex layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#787](https://github.com/macro-inc/macro/pull/787): Closed alternative that patched the virtualizer measurement for the same reversal bug.
