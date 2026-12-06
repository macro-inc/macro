---
pr: 12487
title: "fix(universal-input): submit an edited Search for at once"
date: 2026-11-30
area: "universal-input"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/embedded-search.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.test.ts"
  - "apps/web/src/features/universal-input/primitives/universal-input.ts"
  - "apps/web/src/features/universal-input/views/search-draft.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): submit an edited Search for at once

[#12487](https://github.com/macro-inc/macro/pull/12487), merged 2026-11-30.

## Symptom

Editing Search for in Command K could hide results and block Search Macro or Cmd/Ctrl+Enter until extraction finished.

## Root cause

Manual edits still depended on the asynchronous extraction state before enabling submission or rendering the search.

## Fix

The universal input treats the manually edited draft as ready to search immediately. The embedded Search for field sends the same submit shortcut as the main input.

## How it was found

A browser test with delayed extraction measured the blocked submit and disappearing results.

## Prevention

`universal-input/browser-test/global-search.browser.e2e.ts` exercises submitting edited text while extraction is pending.

## Prior art

None found.
