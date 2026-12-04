---
pr: 6468
title: "fix(docs): reject container text writes and preserve table-cell text"
date: 2026-09-28
area: "docs"
crates:
  - "ai-editing-worker"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tablePlugin.ts"
  - "docs/AGENT_GUIDE/documents.md"
  - "services/ai-editing-worker/src/ai-editing/doc/cell-id-shape.test.ts"
  - "services/ai-editing-worker/src/ai-editing/doc/doc.ts"
severity: user-facing
source: enriched
---

# fix(docs): reject container text writes and preserve table-cell text

[#6468](https://github.com/macro-inc/macro/pull/6468), merged 2026-09-28.

## Symptom

AI text edits targeting a table cell could disappear when the document opened in the browser.

## Root cause

`Doc` accepted container IDs for writes that expected text-bearing blocks, leaving bare inline nodes in table cells. The browser transform deleted those nodes.

## Fix

`services/ai-editing-worker/src/ai-editing/doc/doc.ts` rejects table and list containers for text writes and directs callers to content blocks or `setCell`. `tablePlugin.ts` wraps existing stray text and inline nodes in paragraphs while preserving their order.

## How it was found

_not recorded_

## Prevention

`services/ai-editing-worker/src/ai-editing/doc/cell-id-shape.test.ts` checks rejection before mutation. `apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts` checks that text and links survive in order.

## Prior art

None found.
