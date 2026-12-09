---
pr: 403
title: "fix(recipients): highlight the first suggestion whenever the list changes"
date: 2026-12-09
area: "recipients"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/RecipientMenuContent.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSourceControls.tsx"
  - "apps/web/src/lib/core/component/recipient-highlight.ts"
  - "postmortems/2026/2026-12-09-pr403-highlight-the-first-suggestion-whenever-the-list-changes.md"
severity: user-facing
source: written
---

# fix(recipients): highlight the first suggestion whenever the list changes

[#403](https://github.com/macro-inc/macro-internal/pull/403).

## Symptom

Typing a name quickly in a recipient field sometimes left no suggestion highlighted: Enter did nothing and Tab dropped the typed text. In other cases the row that had been first stayed highlighted after another row moved above it, so Enter picked the second row.

## Root cause

`RecipientSourceControls` moved the highlight to the first row only when the directory source's `windowKey` changed, that is when a page for new text landed. The directory also reads the same page again under the same key as the local cache catches up, and scoped options arrive on their own schedule. Kobalte drops `focusedKey` when its row leaves the collection, so a same-key re-read either left nothing highlighted or kept the old first row highlighted below a new one.

## Fix

A hook in the recipient menu (`createTopRowHighlight`) highlights the first row that can be picked after every change to the menu's rows, including a page that lands while nothing is highlighted. A highlight the person moved off the first row stays on its row while that row is listed. A page appended below a highlighted row leaves it in place. `RecipientSourceControls` keeps only its scroll reset.

## How it was found

A dev walk of #250 on test accounts: in about 2 of 14 fields typed quickly, no suggestion was highlighted once the results settled. A highlight timeline recorded in the page showed it happening only while earlier rows were kept on screen. A jsdom reproduction then showed a same-key re-read losing or misplacing the highlight.

## Prevention

`RecipientSelector.test.tsx` drives the picker with a directory page the test controls. It covers:
- a same-page re-read that reorders the rows;
- a re-read that drops the highlighted row;
- an arrow-key choice that survives a re-read and an appended page;
- a page landing below a recipient already added.

The first two fail on the previous code. The last one failed on an earlier draft of this fix that skipped appended pages even with nothing highlighted.

## Prior art

- [#12808](https://github.com/macro-inc/macro/pull/12808) `postmortems/2026/2026-12-01-pr12808-highlight-a-new-search-s-own-first-result-once.md`: Search's reset ran while old rows were on screen, and new rows didn't retrigger it. The fix follows the first row while the highlight is automatic, which is the rule this fix follows.
- [#10285](https://github.com/macro-inc/macro/pull/10285) `postmortems/2026/2026-11-11-pr10285-keep-menu-selection-ordering-and-paging-stable.md`: key-based resets and position-based selection moved the highlight under the person; anchor by identity.
- [#488](https://github.com/macro-inc/macro/pull/488) `postmortems/2025/2025-12-08-pr488-auto-focus-first-item-in-recipient-selector-when.md`: the original first-row highlight in this picker; Kobalte does not re-highlight by itself after an input change.
- [#9296](https://github.com/macro-inc/macro/pull/9296) `postmortems/2026/2026-11-02-pr9296-stop-enter-from-adding-a-different-contact-than.md`: contacts reordering under Enter; a keyboard choice must be kept.
- [#8228](https://github.com/macro-inc/macro/pull/8228) `postmortems/2026/2026-10-28-pr8228-move-list-focus-to-the-row-that-replaces-a.md`: the same failure in another list, a focused row leaving the list.
