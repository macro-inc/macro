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
source: enriched
---

# fix(mobile channels): "Replying to thread" input when thread has existing replies

[#4943](https://github.com/macro-inc/macro/pull/4943), merged 2026-07-28.

## Symptom

The channel reply composer named the original sender even when replying to an existing thread.

## Root cause

In `UnifiedReplyInput.tsx`, the flag chose the sender whenever a target message existed.

## Fix

Pass a `threadHasReplies` accessor based on the message's reply count from `apps/web/src/features/channel/Channel/Channel.tsx`. Use “Replying to thread” once the thread has replies.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
