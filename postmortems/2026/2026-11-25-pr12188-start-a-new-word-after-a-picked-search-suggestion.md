---
pr: 12188
title: "fix(search): start a new word after a picked search suggestion"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(search): start a new word after a picked search suggestion

[#12188](https://github.com/macro-inc/macro/pull/12188), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Picking a suggestion in the Search field (the Search view's and the universal input's **Search for**) wrote its operator with no space after it, so the next word typed joined onto it (`type:taskbudget`) and the search broke. A picked value is now followed by a space, as Mail's field and the phone's already do, while a picked operator name such as `status:` still takes its value directly. The field's single line was drawn with `white-space: nowrap`, which collapsed that space and put the caret before it, so `soup-view-search-bar.tsx` now uses `white-space: pre`. Browser tests in `operator-suggestions.browser.e2e.ts` type right after a click pick and an Enter pick, in the field and in Cmd+K.

Unrelated: removes `completeSearchOperator` from `search-operator-completions.ts`, which nothing but its own test used.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts`

## Prior art

_not recorded_
