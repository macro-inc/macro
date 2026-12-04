---
pr: 13651
title: "fix(search): highlight the last suggestion on ArrowUp instead of moving the cursor"
date: 2026-12-04
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): highlight the last suggestion on ArrowUp instead of moving the cursor

[#13651](https://github.com/macro-inc/macro/pull/13651), merged 2026-12-04.

## Symptom

With Search's suggestions open and no row highlighted, ArrowUp closed the suggestions and moved the cursor to the start of the field. Suggestions open with none highlighted after every edit, so it happened on the first ArrowUp after typing, whether or not Escape and an edit came first.

## Root cause

`takeRowKey` in `soup-view-search-bar.tsx` handed ArrowUp with no highlighted row to `leaveRows`, which closed the rows and returned false, so the window listener did not prevent the key's default. The Lexical ArrowUp handler also returns false for a host without its own keys, so the browser moved the caret to the start of the single-line field. #12591 made that path deliberate ("the field's own key, as in Mail's"); once #13310 opened rows with none highlighted, every first ArrowUp took it.

## Fix

While rows are open, `takeRowKey` always takes ArrowUp: with none highlighted it highlights the last row, as Command K's own list does; otherwise it moves up, and from the first row back to none. The key's default is prevented, so the cursor stays. ArrowDown is unchanged.

## How it was found

A user report with a screen recording on dev. Reproduced in Chromium on the Search-shaped field fixture: ArrowUp moved the caret from offset 5 to 0 and closed all 8 rows, with or without Escape and an edit first. After the fix the caret stays at 5, the 8 rows stay open and the last is highlighted.

## Prevention

`searchbar-input-keys.test.tsx` covers ArrowUp with none highlighted, the reported Escape-then-edit sequence, and find in a channel (the rows take every arrow, and the find bar's arrows come back once they close). `operator-suggestions.browser.e2e.ts` checks the caret offset in Chromium and `global-search.browser.e2e.ts` checks Command K's Search for.

## Prior art

- [#12591](https://github.com/macro-inc/macro/pull/12591): open rows take arrows, Enter, Tab and Escape; left ArrowUp with no row highlighted to the field, the path this fix closes.
- [#13310](https://github.com/macro-inc/macro/pull/13310): rows open with none highlighted, which made that path the common case.
- [#13318](https://github.com/macro-inc/macro/pull/13318): rows closed with Escape reopen on the next edit, the first step of the report.
- [#7579](https://github.com/macro-inc/macro/pull/7579): the option picker selects its last option on an initial ArrowUp, the same rule.
- [#13068](https://github.com/macro-inc/macro/pull/13068): keeps Command K's highlighted suggestion in view.
