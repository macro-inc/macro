---
pr: 894
title: "fix(channel): channel freezing when too many messages"
date: 2026-01-09
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): channel freezing when too many messages

[#894](https://github.com/macro-inc/macro/pull/894), merged 2026-01-09.

## Symptom

A channel with many messages could freeze as its message list rendered.

## Root cause

Virtua calculated its visible range from many items that initially had size zero in
`MessageListImpl`.

## Fix

`js/app/packages/block-channel/component/MessageList/MessageList.tsx` gives the virtual
list `BASE_ITEM_SIZE` as its initial size estimate and reduces its buffer. The prepend
effect now waits for a message change and skips initial execution.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
