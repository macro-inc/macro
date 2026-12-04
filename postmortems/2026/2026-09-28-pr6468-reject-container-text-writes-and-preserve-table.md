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
source: backfilled
---

# fix(docs): reject container text writes and preserve table-cell text

[#6468](https://github.com/macro-inc/macro/pull/6468), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

AI text writes addressed to a table-cell ID could replace the cell's paragraph with bare text. The browser then deleted that malformed content when opening the document.

This change prevents those writes at their entry point and preserves existing stray inline content:

- `Doc` rejects table, row, cell, and list-container IDs for text insertion/replacement, inline insertion, and block-type changes. The error directs the caller to a paragraph/list-item ID or `setCell`; it does not guess which child to edit. Existing transaction rollback leaves rejected edits unchanged and unsynced.
- The browser's existing table-cell transform wraps stray text and inline nodes in paragraphs instead of deleting them. Node identities, content order, and links survive.
- Container search/replace and whole-table moves retain their existing behavior.

The scope is limited to the AI document adapter, browser table transform, focused tests, and agent guidance. This does not validate the whole editor tree or restore already-deleted content. The existing nested-table removal policy is unchanged.

Validation:
- AI editing worker: 440 tests pass; TypeScript check passes.
- Browser table plugins: 63 tests pass.
- Real Chromium check: malformed cell text and links render in paragraphs in the original order.
- Biome passes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableCellContent.test.ts`
- `services/ai-editing-worker/src/ai-editing/doc/cell-id-shape.test.ts`

## Prior art

_not recorded_
