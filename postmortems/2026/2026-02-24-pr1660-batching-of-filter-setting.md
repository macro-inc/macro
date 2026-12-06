---
pr: 1660
title: "fix(soup): batching of filter setting"
date: 2026-02-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
severity: user-facing
source: enriched
---

# fix(soup): batching of filter setting

[#1660](https://github.com/macro-inc/macro/pull/1660), merged 2026-02-24.

## Symptom

_not recorded_

## Root cause

`SoupFilters` in `js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx` batched local focus-filter changes separately from query-filter changes.

## Fix

The handler wraps the entire filter transition in one batch. Local focus state and query filters update together.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
