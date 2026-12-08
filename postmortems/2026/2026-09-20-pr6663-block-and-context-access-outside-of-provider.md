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
source: enriched
---

# fix(web): block and context access outside of provider scope causing errors

[#6663](https://github.com/macro-inc/macro/pull/6663), merged 2026-09-20.

## Symptom

Markdown features could encounter missing context when rendered outside the legacy block system.

## Root cause

The Markdown comments path depended on block-scoped state for its query and context reads.

## Fix

Query message roots from the document parent in `MessageCommentsProvider.tsx`. Thread document-specific state through the Markdown feature boundary and document the block-adapter rule.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx` for the revised context boundary.

## Prior art

None found.
