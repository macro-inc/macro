---
pr: 8216
title: "fix(database): make every table cell clickable across the full row height"
date: 2026-10-18
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/editor.browser.e2e.ts"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(database): make every table cell clickable across the full row height

[#8216](https://github.com/macro-inc/macro/pull/8216), merged 2026-10-18.

## Symptom

The lower portion of ordinary pipeline table cells ignored clicks when another cell wrapped and increased the row height.

## Root cause

The table cell and its control wrappers sized independently, leaving the control at one line even inside a tall row.

## Fix

Use grid layout on the cell wrapper in `database-table.tsx` and on the root and text wrappers in `grid-cell.tsx`. The interactive control stretches across the row's height.

## How it was found

A user report was reproduced on a tall row in the local pipeline table.

## Prevention

`apps/web/src/features/crm/browser-test/editor.browser.e2e.ts` covers clicking in the lower area of the cell.

## Prior art

None found.
