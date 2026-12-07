---
pr: 13119
title: "fix(search): keep typing in Cmd+K's field after a category click"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/universal-input/browser-test/command-list.browser.e2e.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(search): keep typing in Cmd+K's field after a category click

[#13119](https://github.com/macro-inc/macro/pull/13119), merged 2026-12-02.

## Symptom

Clicking a Command-K category could make subsequent typing miss the search field, even when the menu still responded to arrow keys.

## Root cause

A click focused the category's radio input, including when the category did not change.

## Fix

Track pointer interactions on the category wrapper in `CommandMenu.tsx` and return focus to search after clicks. Clear the pointer marker on keyboard interactions to retain radio navigation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/universal-input/browser-test/command-list.browser.e2e.ts` checks typing after clicking the current and another category.

## Prior art

None found.
