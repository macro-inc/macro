---
pr: 8356
title: "fix(comments): Enter and Escape shortcuts for comment bubbles"
date: 2026-10-22
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/comments/discussion/DiscussionInput.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.test.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(comments): Enter and Escape shortcuts for comment bubbles

[#8356](https://github.com/macro-inc/macro/pull/8356), merged 2026-10-22.

## Symptom

Enter did nothing on a focused document comment bubble, and Escape did not consistently close the reply composer or bubble.

## Root cause

Channel selection shortcuts did not apply to the document comment thread and the active card lacked its own focused keyboard scope.

## Fix

Focus the active comment thread and add Enter reply handling in the shared thread UI. Wire Escape through the reply composer first and close the comment card when Escape reaches it.

## How it was found

A user requested the comment bubble support the same reply and dismissal shortcuts as chat.

## Prevention

Add comment thread key handling coverage in `apps/web/src/lib/core/messages/MessageThread.test.tsx`.

## Prior art

None found.
