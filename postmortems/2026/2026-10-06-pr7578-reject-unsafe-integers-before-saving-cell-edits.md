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
source: enriched
---

# fix(databases): reject unsafe integers before saving cell edits

[#7578](https://github.com/macro-inc/macro/pull/7578), merged 2026-10-06.

## Symptom

Editing a Number cell to an unsafe integer silently saved a rounded value.

## Root cause

The handler in `GridCell.tsx` converted the draft with `Number()` before validating the typed write.

## Fix

The editor uses the shared database number parser before saving. Invalid input stays focused with an error, while valid decimals and exponent notation still save.

## How it was found

_not recorded_

## Prevention

`GridCell.test.tsx` covers rejected and accepted drafts, and `browser-test/table.browser.e2e.ts` checks that an unsafe integer remains in the editor without a write.

## Prior art

None found.
