---
pr: 1394
title: "fix(channel): no more suspending!"
date: 2026-02-06
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/hooks/channel.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: backfilled
---

# fix(channel): no more suspending!

[#1394](https://github.com/macro-inc/macro/pull/1394), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Something about where channelQuery was being defined was causing suspense to constantly trigger

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
