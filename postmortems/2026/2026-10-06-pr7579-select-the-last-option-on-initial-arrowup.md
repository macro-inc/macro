---
pr: 7579
title: "fix(databases): select the last option on initial ArrowUp"
date: 2026-10-06
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/browser-test/table.browser.e2e.ts"
  - "apps/web/src/features/block-database/components/option-picker.test.tsx"
  - "apps/web/src/features/block-database/components/option-picker.tsx"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): select the last option on initial ArrowUp

[#7579](https://github.com/macro-inc/macro/pull/7579), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a select picker and pressing ArrowUp highlighted the penultimate option because the unselected index (`-1`) was included in the wraparound calculation. Start the first upward move at the last option; subsequent navigation still wraps in both directions.

Adds regressions with and without a current selection, a Chromium interaction that commits the last option with Enter, and the matching database interaction guide update.

Validation: 44 focused Vitest tests and `just check` pass. The new Chromium browser regression passes after Vite is warm; a fresh dev-server start can exceed the harness's existing five-second grid-ready assertion.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/browser-test/table.browser.e2e.ts`
- `apps/web/src/features/block-database/components/option-picker.test.tsx`

## Prior art

_not recorded_
