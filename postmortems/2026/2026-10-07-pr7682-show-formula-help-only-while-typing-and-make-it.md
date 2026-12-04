---
pr: 7682
title: "fix(sheets): show formula help only while typing and make it compact"
date: 2026-10-07
area: "sheets"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-spreadsheet/browser-test/editor-interactions.browser.e2e.ts"
  - "apps/web/src/features/block-spreadsheet/components/FormulaInput.test.tsx"
  - "apps/web/src/features/block-spreadsheet/components/FormulaInput.tsx"
  - "apps/web/src/features/block-spreadsheet/core/formula-completion.test.ts"
  - "apps/web/src/features/block-spreadsheet/core/formula-completion.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(sheets): show formula help only while typing and make it compact

[#7682](https://github.com/macro-inc/macro/pull/7682), merged 2026-10-07.

## Symptom

Spreadsheet formula help appeared on a bare equals sign or while navigating an existing formula, including after changing sheets.

## Root cause

`formula-completion.ts` returned a list for a bare equals sign, and `FormulaTextarea` did not distinguish typed input from focus and selection changes.

## Fix

Require a function prefix before suggesting completions. Track typing in `FormulaInput.tsx`, dismiss on outside press or Escape, and compact the popup.

## How it was found

_not recorded_

## Prevention

`FormulaInput.test.tsx` covers input-triggered help and dismissal, `formula-completion.test.ts` covers the completion rules, and `editor-interactions.browser.e2e.ts` covers switching sheets during reference picking.

## Prior art

None found.
