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
source: enriched
---

# fix(comments): release a comment link's highlight when the linked comment is clicked

[#6945](https://github.com/macro-inc/macro/pull/6945), merged 2026-09-24.

## Symptom

Clicking a highlighted Markdown comment from a link did not clear the highlight.

## Root cause

Document threads supplied no effective `onClearTarget` to the shared message thread.

## Fix

Clear the highlight in `CommentMargin.tsx` when the linked comment is clicked. Track the cleared navigation key in `DocumentDiscussion.tsx` so its window stays centered around the root and can highlight a later target.

## How it was found

_not recorded_

## Prevention

The updated tests in `apps/web/src/lib/core/messages`, `lib/core/comments/Thread.test.tsx`, and `features/block-md/component/MessageDocumentDiscussion.test.tsx` cover releasing and rearming the highlight while retaining the linked view.

## Prior art

None found.
