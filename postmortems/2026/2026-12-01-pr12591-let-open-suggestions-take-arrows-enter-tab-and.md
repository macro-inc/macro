---
pr: 12591
title: "fix(search): let open suggestions take arrows, Enter, Tab and Escape"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): let open suggestions take arrows, Enter, Tab and Escape

[#12591](https://github.com/macro-inc/macro/pull/12591), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

While the Search field's operator suggestions were open:

- ArrowDown and ArrowUp moved the highlighted row and also sent the cursor to the field's end or start.
- Enter took a row only after an arrow press, so `assignee:` plus the start of a name was dropped on Enter.
- Tab moved focus to the clear button and left the rows open under it.

The command menu's Search for field is the same component, and there it was worse. Its results and its Escape are hotkeys, and the hotkey engine reads keys on the document in capture phase, before the field. So with results on screen the arrows moved the results and never the rows, Escape closed the whole menu instead of the rows, and Enter did nothing.

## Fix

While rows are open, `SearchbarInput` takes its keys in one window-level capture listener. That runs ahead of the document-level hotkeys, the same way an open @mention menu takes its keys globally. The row branches of the Lexical key handlers are gone, so this one path serves the desktop Search view, the command menu's Search for, and find in a channel. Keys the rows don't take go on to the same handlers as before.

- **Arrows** move only the highlight and prevent the browser's default, so the cursor stays put. ArrowUp with no row highlighted is the field's own key. Past the last row, ArrowDown goes on to the results: the Search view leaves the field as before, and the command menu moves into its result list. Elsewhere an arrow the rows don't take closes them, so the menu never shows two highlights; the rows come back when focus returns to the field. Find in a channel keeps the arrows, and its rows, in the field; it steps through matches only once the rows are closed, as before. Shift or Alt with ArrowDown now extends the selection instead of leaving the field.
- **Enter and Tab** take the highlighted row. With none highlighted, they take the first row only while an operator is still being typed (`assignee:pi`, `type:`, `status:in`). Otherwise Enter does what it did before, and Tab moves focus on and closes the rows. Shift+Tab stays focus order.
- **Escape** closes the rows only.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts`

## Prior art

_not recorded_
