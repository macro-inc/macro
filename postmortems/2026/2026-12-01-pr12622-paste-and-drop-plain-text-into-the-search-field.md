---
pr: 12622
title: "fix(search): paste and drop plain text into the Search field"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-paste.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): paste and drop plain text into the Search field

[#12622](https://github.com/macro-inc/macro/pull/12622), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Text pasted or dropped with formatting kept its heading and bold in the Search field, and Cmd/Ctrl+B bolded it too, so the query reached the search as Markdown (`## **frogs**`), found nothing, and the formatting stuck to what was typed next. The field now inserts only the plain text a paste or drop carries (or its link when there is no plain text), with line breaks and other whitespace runs as single spaces, and ignores formatting commands. Find in a channel and the command menu's Search for use the same field, so they get the fix too.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-paste.test.tsx`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`

## Prior art

_not recorded_
