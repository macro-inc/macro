---
pr: 6945
title: "fix(comments): release a comment link's highlight when the linked comment is clicked"
date: 2026-09-24
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentMargin.tsx"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.test.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.test.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
severity: user-facing
source: backfilled
---

# fix(comments): release a comment link's highlight when the linked comment is clicked

[#6945](https://github.com/macro-inc/macro/pull/6945), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a comment link highlights the linked comment, but clicking it did nothing because document threads gave the shared channel thread a no-op `onClearTarget`, so the highlight stayed until you clicked into the document text (margin comments) or navigated away (Discussion comments, which never cleared at all). The margin thread now clears `highlightedCommentId` on click, and the Discussion section drops the highlight while keeping its timeline window around the linked root, re-arming on the next navigation to a comment; releasing also keeps a thread the link expanded from collapsing. The legacy (flag-off) comment UI is left as is: its highlight already clears on the next editor selection change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx`
- `apps/web/src/lib/core/comments/Thread.test.tsx`
- `apps/web/src/lib/core/messages/DocumentConversation.test.tsx`
- `apps/web/src/lib/core/messages/MessageThread.test.tsx`

## Prior art

_not recorded_
