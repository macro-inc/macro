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
source: backfilled
---

# fix(search): keep typing in Cmd+K's field after a category click

[#13119](https://github.com/macro-inc/macro/pull/13119), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a result category in Cmd+K focused that category's radio input, so whatever the person typed next was lost until they clicked back into the field (the arrow keys still moved the rows, so the menu looked live). The categories are radios, and a click focuses the one clicked whether or not it changes the category, so the fix sits on the click rather than the change: a wrapper around the category tabs notes when a pointer began the interaction and hands focus back to the search field on its clicks, the already-picked category included. A key pressed on a focused category clears that note, so arrow keys there keep moving between categories with focus on them; Tab and Shift+Tab already switched categories without leaving the field. Browser tests click the picked category and then another one and type, expecting the letters in the field and the narrowed row, and move between categories with an arrow key on a focused category, expecting focus to stay there. The agent guide, the web guide's test list and the customer Search page say a click keeps typing in the field.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/browser-test/command-list.browser.e2e.ts`

## Prior art

_not recorded_
