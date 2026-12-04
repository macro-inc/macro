---
pr: 10408
title: "fix(database): open links in database cells"
date: 2026-11-12
area: "database"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-database/browser-test/links.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/records.tsx"
  - "apps/web/src/features/block-database/component/DatabaseGrid.tsx"
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/crm/browser-test/editor.tsx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/pipeline-entries-adapter.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/database/README.md"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/views/database-board-view.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(database): open links in database cells

[#10408](https://github.com/macro-inc/macro/pull/10408), merged 2026-11-12.

## Symptom

Clicking a database text-cell link could also open its editor, and URL cells could display only plain text.

## Root cause

The grid used cell-level edit handlers for link clicks and lacked a link renderer for URL values.

## Fix

Database and CRM hosts provide a `renderLinkValue` slot that uses the shared link component. Grid cells let link gestures act on the link while their other interactions still open the editor.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-database/browser-test/links.browser.e2e.ts` covers link opening and editing on desktop and touch.

## Prior art

None found.
