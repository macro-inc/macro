---
pr: 1000
title: "fix(unified-list): filter menu causing layout thrash"
date: 2026-01-14
area: "unified-list"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix(unified-list): filter menu causing layout thrash

[#1000](https://github.com/macro-inc/macro/pull/1000), merged 2026-01-14.

## Symptom

Opening the unified list filter menu could cause layout thrashing.

## Root cause

In `UnifiedListView.tsx`, `PropertyFilterControl` could suspend without a boundary local to its section.

## Fix

`UnifiedListView.tsx` wraps the property filter section in `Suspense`. A suspension in that control is handled within the filter menu.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
