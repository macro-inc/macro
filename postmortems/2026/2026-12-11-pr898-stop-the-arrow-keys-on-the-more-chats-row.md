---
pr: 898
title: "fix(search): stop the arrow keys on the more chats row"
date: 2026-12-11
area: "search"
crates:
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/soup-view/search-more-chats.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-11-pr898-stop-the-arrow-keys-on-the-more-chats-row.md"
severity: user-facing
source: written
---

# fix(search): stop the arrow keys on the more chats row

[#898](https://github.com/macro-inc/macro-internal/pull/898).

## Symptom

In desktop Search, ArrowDown (or j) from the last best match jumped past the "N more chats" row to the first More Results row, and ArrowUp skipped it on the way back. The row was reachable only with Tab, through every best match's checkbox, and no arrow key unfolded it.

## Root cause

The fold row is drawn inside the last featured row's slot, not as a row of its own, and the list's arrow, j and k navigation walks only the rows in `soup.rows()`. #12087 added the row as a button for the mouse and Tab, and #13428 taught ArrowLeft and H to fold from a listed chat, but nothing let navigation stop on the row itself.

## Fix

Navigation now stops on the fold row between the row it sits under and the next one: the keyboard lands on its button, with no row focused, so Enter presses it and row keys (reminders, Done, selection) act on no row. ArrowRight or L lists the chats and ArrowLeft or H folds them, as on a group header; H is not a reminder there. Leaving the row moves on from the row it sits under, down from it stays when nothing follows, and a row the pointer moves onto takes the keyboard back, Enter included, as it does from any row. The first-row focus treats the fold row as a place the person moved to, so arriving results don't pull focus back to the top. The row shows the list's keyboard highlight.

## How it was found

A dev check of the Search freeze fix pressed ArrowDown through the best matches and never reached the row.

## Prevention

`use-soup-navigation-hotkeys.test.ts` steps ArrowDown, ArrowUp, j and k onto and off the fold row, including at the end of the list and after the pointer focuses a row, starts Shift+arrow selection from it, and checks ArrowRight, ArrowLeft and H on it, folded and listed. These fail without the change. The first-row focus guard and the pointer handing Enter back to a row live in the view and were checked in the browser.

## Prior art

- [#12087](https://github.com/macro-inc/macro/pull/12087): added the best matches and the fold row outside the row model, the root of this bug.
- [#13428](https://github.com/macro-inc/macro/pull/13428): folded listed chats with ArrowLeft and H through a Search option on the navigation hotkeys, which this extends.
- [#13345](https://github.com/macro-inc/macro/pull/13345): Enter on a button marked `data-owns-enter` presses it instead of opening the focused row.
- [#12750](https://github.com/macro-inc/macro/pull/12750): first-row focus keeps a row the person moved to; the fold row must count as one.
- [#5524](https://github.com/macro-inc/macro/pull/5524): arrows and j/k skip group headers; this keeps that.
