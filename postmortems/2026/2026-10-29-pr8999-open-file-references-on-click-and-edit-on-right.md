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
source: backfilled
---

# fix(databases): open file references on click and edit on right-click

[#8999](https://github.com/macro-inc/macro/pull/8999), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Clicking a populated document/file reference opened the picker instead of the file, and replacing a reference had no cell-level context action.

MACRO-01a17a7d-7863-775e-ba84-6cdd868cb127
MACRO-01a180a6-54e0-7c12-8299-4c2e136c9b42

## Fix

- Open document/file references from any column, including record fields, through the existing split layout. Resolve the authorized preview first so each file uses its own viewer and unavailable references do not navigate.
- Keep the database open in another desktop split. Use the existing forward-navigation policy on touch rather than creating a desktop split.
- Right-click an editable, populated reference to choose a replacement. Preserve Enter to open, F2 to edit, Escape to cancel, and click-to-pick for empty references. Read-only references remain openable.
- Cover the shared cell, records-view integration, file-type navigation, and touch behavior. Browser proof uses the real records view over local sample data with an injected picker and navigation host; production preview and split routing are covered separately by adapter tests.
- Update the database interaction guide and web verification instructions.

Before and after (local sample-data fixture):

| Before: click opens picker | After: click opens referenced file |
| --- | --- |
|  |  |

Right-click opens the replacement picker:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/browser-test/records.tsx`
- `apps/web/src/features/block-database/browser-test/references.browser.e2e.ts`
- `apps/web/src/features/block-database/navigation-adapter.test.ts`
- `apps/web/src/features/database/components/grid-cell.test.tsx`

## Prior art

_not recorded_
