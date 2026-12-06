---
pr: 6298
title: "fix(md): include task chip titles in document find"
date: 2026-09-10
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlightTarget.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(md): include task chip titles in document find

[#6298](https://github.com/macro-inc/macro/pull/6298), merged 2026-09-10.

## Symptom

Ctrl+F in a Markdown document did not find text that appeared only in an inline task chip.

## Root cause

`findAndReplacePlugin.ts` excluded document mention nodes from its text index.

## Fix

The plugin indexes the stored title of document mentions. `searchHighlightTarget.ts` locates the matching substring in a chip or uses the whole chip when its title is collapsed. Match counts come from search results.

## How it was found

A browser check demonstrated a task-title substring producing one highlighted match.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.test.ts` covers task chip titles and nearby regular text. The patch also adds tests for chip highlight placement.

## Prior art

None found.
