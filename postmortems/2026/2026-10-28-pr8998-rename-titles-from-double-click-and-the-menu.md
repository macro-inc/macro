---
pr: 8998
title: "fix(databases): rename titles from double-click and the menu"
date: 2026-10-28
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/features/block-database/views/database-page-actions.test.tsx"
  - "apps/web/src/features/database/components/database-title.test.tsx"
  - "apps/web/src/features/database/components/database-title.tsx"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(databases): rename titles from double-click and the menu

[#8998](https://github.com/macro-inc/macro/pull/8998), merged 2026-10-28.

## Symptom

Double-clicking a database title did nothing, and menu Rename could target a competing inline editor.

## Root cause

The custom split title was evaluated twice, registering two editors. The database title did not bind double-click to its edit action.

## Fix

Render the resolved custom title once in `SplitLabel.tsx`. Reuse the permission-checked editor entry point for both menu Rename and title double-click in `database-title.tsx`.

## How it was found

_not recorded_

## Prevention

Add real header and editor registration coverage in `features/database/components/database-title.test.tsx` and `features/block-database/views/database-page-actions.test.tsx`.

## Prior art

None found.
