---
pr: 186
title: "fix: arrow keys in channel work to navigate messages"
date: 2025-11-17
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix: arrow keys in channel work to navigate messages

[#186](https://github.com/macro-inc/macro/pull/186), merged 2025-11-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Arrow keys were getting over-ridden to control Soup navigation. Instead arrow keys now work to navigate messages, as expected.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
