---
pr: 5331
title: "fix(md): improve scroll-to-comment lifecyle logic"
date: 2026-07-31
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentsProvider.tsx"
  - "apps/web/src/features/block-md/comments/documentDiscussionSource.ts"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/signal/markdownBlockData.ts"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/comments/discussion/types.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.ts"
severity: user-facing
source: enriched
---

# fix(md): improve scroll-to-comment lifecyle logic

[#5331](https://github.com/macro-inc/macro/pull/5331), merged 2026-07-31.

## Symptom

Opening a Markdown comment link could fail to scroll to the discussion or fail to repeat the scroll for the same target.

## Root cause

`CommentsProvider` keyed navigation to comment data availability without coordinating editor location readiness and the mounted discussion element.

## Fix

`MarkdownEditor.tsx` publishes location readiness, and `documentDiscussionSource.ts` tracks the target request revision. `CommentsProvider.tsx` keeps pending targets, while `Discussion.tsx` uses mounted comment elements and request revisions to apply each scroll.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
