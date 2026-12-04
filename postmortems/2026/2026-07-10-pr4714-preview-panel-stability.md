---
pr: 4714
title: "fix(soup): preview panel stability"
date: 2026-07-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-preview-pane-visibility.ts"
  - "js/app/packages/app/component/next-soup/soup-view/views/companies/CompanyKanban.tsx"
severity: user-facing
source: enriched
---

# fix(soup): preview panel stability

[#4714](https://github.com/macro-inc/macro/pull/4714), merged 2026-07-10.

## Symptom

Soup preview visibility could be unstable as the selected entity changed.

## Root cause

The filter toolbar and chat composer derived open state from the presence of `soup.previewEntity()`, coupling panel visibility to selection.

## Fix

Track open state separately in `soup-view-context.tsx` and capture it in the split's entry state. Update the toolbar and chat composer to use preview visibility and pass the selected entity separately.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
