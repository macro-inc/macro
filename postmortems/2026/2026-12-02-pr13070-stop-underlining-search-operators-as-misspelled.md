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
source: enriched
---

# fix(search): stop underlining search operators as misspelled

[#13070](https://github.com/macro-inc/macro/pull/13070), merged 2026-12-02.

## Symptom

The browser underlined search operators and addresses as misspellings.

## Root cause

The shared Markdown editor shell exposed no spellcheck setting to search fields.

## Fix

Pass a `spellcheck` prop through `MarkdownShell` and disable spelling in operator-enabled `SearchbarInput` fields. Keep it enabled for drafts in phone Search.

## How it was found

_not recorded_

## Prevention

`searchbar-input-operators.test.tsx` and `apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts` cover operator spellcheck and mobile draft behavior.

## Prior art

None found.
