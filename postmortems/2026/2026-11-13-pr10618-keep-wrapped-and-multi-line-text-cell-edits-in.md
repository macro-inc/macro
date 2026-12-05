---
pr: 10618
title: "fix(database): keep wrapped and multi-line text cell edits in their row"
date: 2026-11-13
area: "database"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/cell-text-editor/CellMentionEditor.tsx"
  - "apps/web/src/components/cell-text-editor/cell-mention-dom.test.ts"
  - "apps/web/src/components/cell-text-editor/cell-mention-dom.ts"
  - "apps/web/src/components/cell-text-editor/types.ts"
  - "apps/web/src/features/block-database/browser-test/multiline.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/rapid.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/records.tsx"
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/crm/browser-test/editor.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/editor.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(database): keep wrapped and multi-line text cell edits in their row

[#10618](https://github.com/macro-inc/macro/pull/10618), merged 2026-11-13.

## Symptom

Editing a multiline database or Pipeline text cell could commit on Shift+Enter or move to another row when arrowing through wrapped text. Opening and closing could rewrap the value.

## Root cause

The editor used the grid's Shift+Enter navigation and treated only explicit breaks as line boundaries. Open and closed text styles differed.

## Fix

The database text editor opts into line breaks on Shift+Enter, preserves caret position across breaks, and accounts for wrapped lines before yielding arrow navigation. The closed and open cell styles display multiline values consistently.

## How it was found

_not recorded_

## Prevention

The database `multiline.browser.e2e.ts` and CRM `editor.browser.e2e.ts` cover keyboard and multiline behavior.

## Prior art

- [#9650](https://github.com/macro-inc/macro/pull/9650): Fixed the earlier wrapping cell overlap in the same editor.
