---
pr: 13691
title: "fix(search): keep the highlighted suggestion in view in a short split or Command K"
date: 2026-12-04
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-suggestions.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): keep the highlighted suggestion in view in a short split or Command K

[#13691](https://github.com/macro-inc/macro/pull/13691), merged 2026-12-04.

## Symptom

In a short Search split, or a very short Command K, the arrows could highlight a suggestion that was cut off, and Enter picked a row nobody could see. ArrowUp from the field highlights the last row, the one most likely to be cut off, in one press.

## Root cause

`SearchOperatorSuggestions` scrolled its highlighted row into view only when the list overflowed on its own. The Search view lists the rows in the page's flow with no height limit, so the list never overflowed: the split clipped the rows past its bottom (it hides what overflows without scrolling). Command K gives the rows at least about three rows' room (#13068); three rows or fewer fit that, so in a card too short to show them the list didn't overflow either and nothing scrolled.

## Fix

When the rows fit the list but the nearest box clipping them is one a person can scroll (Command K's card), the list now scrolls its highlighted row into view through that box; a box that only hides what overflows it, such as a split, is still never scrolled for them. Rows listed in the Search view take the room between their slot and the split's visible bottom, with no least room, so only the list scrolls and the split never does.

## How it was found

Found while fixing ArrowUp over Search's suggestions (#13651). On dev, in a 300px-tall window, the Search view's last row sat at 283 to 315px while the split ended at 293px. In the Command K fixture at 320px, every row highlighted for `type:m` (3 rows) or `type:d` (1 row) stayed hidden.

## Prevention

`operator-suggestions.browser.e2e.ts` walks ArrowUp and ArrowDown through every row in a short split fixture and checks that each highlighted row is shown whole and the split doesn't scroll. `global-search.browser.e2e.ts` does the same for three rows in a 320px Command K. Both fail without the change.

## Prior art

- [#13068](https://github.com/macro-inc/macro/pull/13068): measured Command K's room below the field and scrolled a list that overflows it; the gate on the list's own overflow came from there.
- [#12149](https://github.com/macro-inc/macro/pull/12149): moved the Search view's rows into the page's flow above the results, the host this fix caps.
- [#13651](https://github.com/macro-inc/macro/pull/13651): ArrowUp from the field highlights the last row, which made the cut-off row reachable in one press.
- [#3083](https://github.com/macro-inc/macro/pull/3083): skipped scrolling Command K's results while their height settled; this fix scrolls only when the highlighted row or the measured room changes.
