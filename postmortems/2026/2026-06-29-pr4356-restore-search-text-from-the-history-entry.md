---
pr: 4356
title: "fix(soup): restore search text from the history entry directly on mount"
date: 2026-06-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): restore search text from the history entry directly on mount

[#4356](https://github.com/macro-inc/macro/pull/4356), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The search editor reads its initial text once at mount from the provider's `searchText()` signal, but the soup provider persists across content swaps (#3935), so on re-entry that signal can lag the per-entry restore and the editor opens empty with no recovery. Read the persisted search text off the history entry directly so the editor opens with it regardless of restore ordering.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
