---
pr: 12668
title: "fix(search): keep Cmd+K on Search for unless a row matches, find `#name` channels, reopen on All"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/core/channel-name-query.ts"
  - "apps/web/src/features/command/core/default-result-index.test.ts"
  - "apps/web/src/features/command/core/default-result-index.ts"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/state.test.ts"
  - "apps/web/src/features/command/state.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/universal-input/browser-test/command-list.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep Cmd+K on Search for unless a row matches, find `#name` channels, reopen on All

[#12668](https://github.com/macro-inc/macro/pull/12668), merged 2026-12-01.

## Symptom

Command-K could default to an unrelated result, fail to find channels from a hash-prefixed name, and reopen on the previous category.

## Root cause

The default selected the first cached subsequence result, the ranker received the leading hash unchanged and the category reset was never invoked.

## Fix

Make `defaultCommandResultIndex` require a meaningful name match before leaving Search for. Route hash-prefixed text to channel name search and reset the category to All on close.

## How it was found

_not recorded_

## Prevention

Add selection, mobile hash query and category reset tests in `default-result-index.test.ts`, `MobileSearchResults.test.tsx` and `state.test.ts`, plus the Command-K browser regression.

## Prior art

None found.
