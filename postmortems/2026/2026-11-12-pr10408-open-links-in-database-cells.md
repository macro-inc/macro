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
source: backfilled
---

# fix(database): open links in database cells

[#10408](https://github.com/macro-inc/macro/pull/10408), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A URL in a database cell could not be followed. Text cells already rendered links, but clicking one also opened the cell's editor; URL-type cells showed plain text.

## Fix

- Hosts supply a `renderLinkValue` slot next to `renderTextValue`. Macro databases, CRM pipeline tables and the pipeline record form render URL values with the same link component documents use (hover preview, Macro links open in the app, others in a browser tab).
- A click on a link inside a cell, or a board card title, opens the link and leaves the cell alone. Clicking elsewhere in the cell, Enter on the cell, or typing still edits it. Enter on a focused link opens it, and right-click on a link shows the browser's link menu instead of the row menu.
- URL values link only when they name a domain, `localhost` or an email address, so placeholders such as `TBD` stay plain text.
- Backend-free browser regression `links.browser.e2e.ts` (desktop and touch) covers both column types, editing, read-only cells and the context menu; it fails on main.

Before/after recording: https://claude.ai/artifact/TuVBmVJjYZJoSp5zQcc2a1

MACRO-01a1cb96-256f-783c-8292-ccdf6193a2e8

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/browser-test/links.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/records.tsx`
- `apps/web/src/features/crm/browser-test/editor.tsx`

## Prior art

_not recorded_
