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
source: backfilled
---

# fix(search): keep Cmd+K on Search for unless a row matches, find `#name` channels, reopen on All

[#12668](https://github.com/macro-inc/macro/pull/12668), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/core/default-result-index.test.ts`
- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/state.test.ts`
- `apps/web/src/features/universal-input/browser-test/command-list.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/fixture.tsx`

## Prior art

_not recorded_
