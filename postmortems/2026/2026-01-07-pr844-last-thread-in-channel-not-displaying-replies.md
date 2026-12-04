---
pr: 844
title: "fix(channel): Last thread in channel not displaying replies"
date: 2026-01-07
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): Last thread in channel not displaying replies

[#844](https://github.com/macro-inc/macro/pull/844), merged 2026-01-07.

## Symptom

Replies failed to render for the last thread in a channel.

## Root cause

_not recorded_

## Fix

`MessageListImpl` in `MessageList.tsx` adds a tiny empty fallback element for the last message, at index zero. The change uses that element as a temporary workaround for the missing replies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
