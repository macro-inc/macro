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
source: enriched
---

# fix(databases): select the last option on initial ArrowUp

[#7579](https://github.com/macro-inc/macro/pull/7579), merged 2026-10-06.

## Symptom

The first ArrowUp in a database select picker highlighted the second-to-last option.

## Root cause

`OptionPicker` included the initial active index of minus one in modular wraparound.

## Fix

`option-picker.tsx` handles the first move explicitly, choosing the last item on Up and the first on Down. Once a row is active, navigation keeps wrapping.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-database/components/option-picker.test.tsx` covers opening with and without a selection. `apps/web/src/features/block-database/browser-test/table.browser.e2e.ts` checks ArrowUp and Enter commit the last option.

## Prior art

None found.
