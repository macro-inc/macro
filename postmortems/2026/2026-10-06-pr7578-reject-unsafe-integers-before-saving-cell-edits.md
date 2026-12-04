---
pr: 7578
title: "fix(databases): reject unsafe integers before saving cell edits"
date: 2026-10-06
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/browser-test/table.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/table.tsx"
  - "apps/web/src/features/block-database/component/GridCell.test.tsx"
  - "apps/web/src/features/block-database/component/GridCell.tsx"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): reject unsafe integers before saving cell edits

[#7578](https://github.com/macro-inc/macro/pull/7578), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Editing a Number cell with `9007199254740993` silently saved `9007199254740992`: the editor called `Number()` before the typed write validated the value. Use the existing database number parser so unsafe integers and invalid numeric syntax keep the original draft focused with an error. Signed decimals and scientific notation still save normally.

Adds regression coverage for rejected and accepted drafts, a Chromium interaction test that verifies no write occurs for the unsafe integer, and the corresponding database interaction guide update.

Validation: 73 focused Vitest tests, `just check`, and the full app TypeScript check pass (TypeScript requires a 12 GB Node heap here). The new Chromium browser regression passes after Vite is warm; a fresh dev-server start can exceed the harness's existing five-second grid-ready assertion. A separate full database browser run passed all six tests.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/browser-test/table.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/table.tsx`
- `apps/web/src/features/block-database/component/GridCell.test.tsx`

## Prior art

_not recorded_
