---
pr: 4082
title: "fix(soup): make g->d hotkey work"
date: 2026-06-15
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/documents-filter-controllers.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
  - "js/app/packages/core/hotkey/tokens.ts"
severity: user-facing
source: enriched
---

# fix(soup): make g->d hotkey work

[#4082](https://github.com/macro-inc/macro/pull/4082), merged 2026-06-15.

## Symptom

The G then D shortcut did not open the Markdown-filtered Documents view.

## Root cause

The sidebar lacked a dedicated hotkey registration and a way to apply the Markdown filter to an existing Documents split.

## Fix

`sidebar.tsx` registers the shortcut and routes it through the Documents filter controller for an existing split. `componentRegistry.tsx` merges initial filter parameters for a newly opened view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
