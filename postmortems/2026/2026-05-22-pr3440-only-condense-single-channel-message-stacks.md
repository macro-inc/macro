---
pr: 3440
title: "fix(mobile): only condense single channel-message stacks"
date: 2026-05-22
area: "mobile"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): only condense single channel-message stacks

[#3440](https://github.com/macro-inc/macro/pull/3440), merged 2026-05-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Previously, any single mobile notification stack collapsed into the condensed entity row layout. That's the right behavior for "new messages" in a channel — the channel entity preview already conveys the gist — but it hides per-stack context for replies, mentions, and other notification types when they happen to be the only stack.

Now we only condense single-stack groups when the stack type is `channel_message_send`; everything else renders as a stack.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
