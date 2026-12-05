---
pr: 3780
title: "fix(email): stop backspace from deselecting an inbox in the selector"
date: 2026-06-04
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
severity: user-facing
source: enriched
---

# fix(email): stop backspace from deselecting an inbox in the selector

[#3780](https://github.com/macro-inc/macro/pull/3780), merged 2026-06-04.

## Symptom

Pressing Backspace in the inbox picker with an empty search box unchecked the last selected inbox.

## Root cause

The combobox retained its default removal behavior when Backspace was pressed without search text.

## Fix

Set `removeOnBackspace={false}` in `SearchableMultiSelect` and `SearchableMultiSelectInline` in `searchable-multi-select.tsx`. Backspace can no longer remove an inbox selection in those pickers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
