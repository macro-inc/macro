---
pr: 8999
title: "fix(databases): open file references on click and edit on right-click"
date: 2026-10-29
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-database/browser-test/records.tsx"
  - "apps/web/src/features/block-database/browser-test/references.browser.e2e.ts"
  - "apps/web/src/features/block-database/component/DatabaseGrid.tsx"
  - "apps/web/src/features/block-database/navigation-adapter.test.ts"
  - "apps/web/src/features/block-database/navigation-adapter.ts"
  - "apps/web/src/features/database/components/grid-cell.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/views/database-records-view.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(databases): open file references on click and edit on right-click

[#8999](https://github.com/macro-inc/macro/pull/8999), merged 2026-10-29.

## Symptom

Clicking a populated document or file reference in a database opened the picker instead of the referenced file.

## Root cause

Reference cells had no separate open callback or context action for replacing a populated value.

## Fix

`DatabaseGrid.tsx` and `database-records-view.tsx` pass the open callback through to the record fields. `navigation-adapter.ts` resolves the authorized preview and opens the appropriate viewer. `grid-cell.tsx` opens the replacement editor on right-click when the cell is editable.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-database/browser-test/references.browser.e2e.ts`, `apps/web/src/features/block-database/navigation-adapter.test.ts`, and `apps/web/src/features/database/components/grid-cell.test.tsx` cover reference opening, editing, and routing.

## Prior art

None found.
