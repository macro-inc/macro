---
pr: 407
title: "fix: command k tab cycle hard crash"
date: 2025-12-02
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/app/component/command/Konsole.tsx"
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
severity: user-facing
source: enriched
---

# fix: command k tab cycle hard crash

[#407](https://github.com/macro-inc/macro/pull/407), merged 2025-12-02.

## Symptom

Cycling categories with Tab in the command menu could crash it.

## Root cause

In `KonsoleItem.tsx`, `findNextCategoryIndex` used the length of the full category list while cycling visible categories.

## Fix

Use `listVisible().length` when computing the next category. Rename `getCategoryIndex` at both selection-mode call sites and simplify result filtering in `Konsole.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
