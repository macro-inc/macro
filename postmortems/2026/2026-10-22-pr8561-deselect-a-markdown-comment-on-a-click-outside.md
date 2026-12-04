---
pr: 8561
title: "fix(comments): deselect a markdown comment on a click outside"
date: 2026-10-22
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentMargin.test.tsx"
  - "apps/web/src/features/block-md/comments/CommentMargin.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): deselect a markdown comment on a click outside

[#8561](https://github.com/macro-inc/macro/pull/8561), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

A selected markdown comment (its margin card shifted toward the text, its
Resolve button shown, its text highlighted) stayed selected after clicking
another split, the sidebar, the document header or empty page. Only moving
the caret in the document text released it. On dev the card, its Resolve
button and its highlighted text all stayed after a click in the sidebar or
in a channel split, and the narrow-layout badge stayed selected after its
popover closed.

Escape did not fully deselect the card either: clicking a card selects its
mark (`MARK_SELECTED_COMMENT_COMMAND`), and a selected mark keeps its thread
active through `highlightedCommentThreads`, so clearing
`activeCommentThread` alone left the card looking selected.

## Fix

While the margin shows an open, saved thread, `CommentMargin` listens for
`pointerdown` on the document in the capture phase. A press releases the
thread unless it lands:

- in the margin (cards, badges, the minimized popover),
- in the editor root, where the editor's selection sync already decides
  which threads are active,
- outside the app's root under `<body>`, i.e. in a layer portaled beside the
  app, such as a card's reaction picker or delete confirmation.

Releasing a markdown thread now also dispatches
`MARK_SELECTED_COMMENT_COMMAND` with no ids, which clears the mark highlight
and, through the provider's existing sync, the thread's highlight.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/comments/CommentMargin.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/comments/commentPlugin.test.ts`

## Prior art

_not recorded_
