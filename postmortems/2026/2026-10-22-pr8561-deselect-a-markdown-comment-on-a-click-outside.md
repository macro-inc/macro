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
source: enriched
---

# fix(comments): deselect a markdown comment on a click outside

[#8561](https://github.com/macro-inc/macro/pull/8561), merged 2026-10-22.

## Symptom

A selected Markdown comment could stay highlighted after clicking another split, the sidebar, or blank space. Escape could also leave the visual highlight active.

## Root cause

Selection sync relied on the editor, and clearing `activeCommentThread` did not clear the selected Lexical mark.

## Fix

In `CommentMargin.tsx`, a document pointer listener releases saved selections on outside app presses. Release also clears the selected mark through `commentPlugin.ts`, while margin, editor, and nested portal interactions keep their normal handling.

## How it was found

The behavior was observed in the development app in both regular and narrow layouts.

## Prevention

`CommentMargin.test.tsx` covers outside deselection and portal interactions.

## Prior art

- [#6945](https://github.com/macro-inc/macro/pull/6945): Addressed a retained highlight on the linked-comment path.
