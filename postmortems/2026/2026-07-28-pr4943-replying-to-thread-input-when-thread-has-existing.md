---
pr: 4943
title: "fix(mobile channels): \"Replying to thread\" input when thread has existing replies"
date: 2026-07-28
area: "mobile channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/UnifiedReplyInput.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile channels): "Replying to thread" input when thread has existing replies

[#4943](https://github.com/macro-inc/macro/pull/4943), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Updated the unified reply input to display "Replying to thread" when the target thread already has replies, instead of showing the original message sender's name.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
