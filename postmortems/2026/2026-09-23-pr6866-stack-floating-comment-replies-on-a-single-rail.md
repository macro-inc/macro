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
source: backfilled
---

# fix(comments): stack floating comment replies on a single rail

[#6866](https://github.com/macro-inc/macro/pull/6866), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A document comment thread has exactly one root, so the channel thread's indented replies and branching rail add nesting that means nothing there. Threads rendered in the markdown comment card (and the touch comment drawer, which uses the same `ThreadBody`) now pass `monorail` to `ChannelThread`: replies stay in the root's avatar column and one straight rail joins the avatars, with no elbow into the reply button or composer. Channel threads and the Discussion panel keep the existing layout.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
