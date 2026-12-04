---
pr: 6866
title: "fix(comments): stack floating comment replies on a single rail"
date: 2026-09-23
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadRepliesContainer.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyMonorail.tsx"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
severity: user-facing
source: enriched
---

# fix(comments): stack floating comment replies on a single rail

[#6866](https://github.com/macro-inc/macro/pull/6866), merged 2026-09-23.

## Symptom

Replies in floating Markdown comment threads appeared indented under a branching rail.

## Root cause

The comment thread reused the channel thread's branch layout for a single-root conversation.

## Fix

Pass `monorail` from the comment thread body into `ChannelThread.tsx`. Keep replies in the root avatar column and render a straight rail without an elbow off the composer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
