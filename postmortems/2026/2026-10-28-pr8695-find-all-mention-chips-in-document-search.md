---
pr: 8695
title: "fix(md): find all mention chips in document search"
date: 2026-10-28
area: "md"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/calendar-description.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/tests/mentionTrigger.test.ts"
  - "docs/agent-guide/documents.md"
  - "packages/lexical-core/nodes/UserMentionNode.ts"
  - "packages/lexical-core/tests/internal-transformer-fallbacks.test.ts"
severity: user-facing
source: enriched
---

# fix(md): find all mention chips in document search

[#8695](https://github.com/macro-inc/macro/pull/8695), merged 2026-10-28.

## Symptom

Find in a markdown document could miss visible user and group mentions.

## Root cause

 `findAndReplacePlugin` ignored user mention nodes, and `UserMentionNode.getTextContent`
omitted the at-sign from the visible label. Highlighting was limited to the document
mention shape.

## Fix

`findAndReplacePlugin.ts` searches mention text and skips replacements spanning a chip.
`searchHighlightTarget.ts` maps offsets onto mention elements, and
`packages/lexical-core/nodes/UserMentionNode.ts` returns the visible label.

## How it was found

A user reported that find missed a user mention beside a searchable document mention.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts`
tests user, group, and contact matching and replacement protection.
`searchHighlightTarget.test.ts` covers chip highlights.

## Prior art

- [#6298](https://github.com/macro-inc/macro/pull/6298): Adds title search for document and task chips while leaving user mentions ignored.
