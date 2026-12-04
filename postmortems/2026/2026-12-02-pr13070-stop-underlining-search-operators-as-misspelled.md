---
pr: 13070
title: "fix(search): stop underlining search operators as misspelled"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-operators.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShellContent.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): stop underlining search operators as misspelled

[#13070](https://github.com/macro-inc/macro/pull/13070), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The browser's spell checker underlined operators such as `type:task` and addresses in the search fields that read them. The editor shell now takes a `spellcheck` prop, and `SearchbarInput` sets it off whenever it reads operators: the Search view, Command K's **Search for** and find in a channel. Phone Search turns spelling off while it reads a search and leaves it on while it holds a draft, so notes and messages written there are still checked.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-operators.test.tsx`
- `apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts`

## Prior art

_not recorded_
