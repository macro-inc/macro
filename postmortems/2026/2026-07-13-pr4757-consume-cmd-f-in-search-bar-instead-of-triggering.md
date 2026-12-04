---
pr: 4757
title: "fix(soup): consume cmd+f in search bar instead of triggering browser find"
date: 2026-07-13
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix(soup): consume cmd+f in search bar instead of triggering browser find

[#4757](https://github.com/macro-inc/macro/pull/4757), merged 2026-07-13.

## Symptom

Pressing Command-F while the Soup or email search bar was focused opened the browser's Find UI.

## Root cause

The search bar shortcut lacked `runWithInputFocused`, so the app skipped it while the editor had focus.

## Fix

Enable that option in `soup-view-search-bar.tsx`. Have the shortcut select the search query in the Lexical editor.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
