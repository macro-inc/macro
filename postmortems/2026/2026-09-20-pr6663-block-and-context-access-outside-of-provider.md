---
pr: 6663
title: "fix(web): block and context access outside of provider scope causing errors"
date: 2026-09-20
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "apps/web/src/features/block-md/comments/messageCommentsResource.ts"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/context/LexicalWrapperContext.tsx"
  - "docs/STYLE_GUIDE.md"
severity: user-facing
source: backfilled
---

# fix(web): block and context access outside of provider scope causing errors

[#6663](https://github.com/macro-inc/macro/pull/6663), merged 2026-09-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes issues with reading contexts outside of the block system for markdown block things

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx`

## Prior art

_not recorded_
