---
pr: 4356
title: "fix(soup): restore search text from the history entry directly on mount"
date: 2026-06-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix(soup): restore search text from the history entry directly on mount

[#4356](https://github.com/macro-inc/macro/pull/4356), merged 2026-06-29.

## Symptom

Returning to a search from split history could open an empty search field.

## Root cause

`SoupSearchbar` initialized its editor once from a provider signal. The provider could outlive the view and update that signal after the editor had already mounted.

## Fix

`soup-view-search-bar.tsx` reads `search.text` directly from `currentEntryState()` when it is a string. It falls back to the signal and initial prop when the history entry does not contain a string.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3935](https://github.com/macro-inc/macro/pull/3935): Changed the Soup provider to persist across content swaps.
