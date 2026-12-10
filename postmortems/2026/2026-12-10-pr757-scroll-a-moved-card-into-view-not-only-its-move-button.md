---
pr: 757
title: "fix(crm): scroll a moved card into view, not only its Move button"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/views/database-board-view.test.tsx"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr757-scroll-a-moved-card-into-view-not-only-its-move-button.md"
severity: user-facing
source: written
---

# fix(crm): scroll a moved card into view, not only its Move button

[#757](https://github.com/macro-inc/macro-internal/pull/757).

## Symptom

On a desktop pipeline board, after a card's Move menu moved it to a lane left of where the board was scrolled, the board scrolled only far enough to show the card's Move button at the card's right edge. The card's name and the lane's title stayed off-screen, so the person could not see what they had just moved.

## Root cause

`focusMoveButton` in `apps/web/src/features/database/components/database-board.tsx`, added by #730, focused the Move button and then called `scrollIntoView({ block: 'nearest', inline: 'nearest' })` on the button itself. With `nearest`, the board scrolls the least distance that shows the button. The button sits at the card's right edge, so a lane to the left came in only as far as that edge. A lane to the right looked right by chance, because the least scroll that shows the right edge shows the whole card.

## Fix

The board scrolls the card element (`[data-kanban-card]`) into view with the same `nearest` options, then the button, and keeps focusing the button with `preventScroll`. A card is narrower than its lane, so the whole card comes into view from either side; the second scroll does nothing then, and only matters for a card taller than its lane, where `nearest` alone could leave the header with the focused button out of view. A phone still does not scroll.

## How it was found

The dev walk of #730, moving a card back to the first lane from the board's far right.

## Prevention

The board view test spies on `scrollIntoView` and checks that, after a Move-menu move and after a refused move puts the card back, the card was scrolled into view. It fails on the code before this fix.

## Prior art

- [#730](https://github.com/macro-inc/macro-internal/pull/730) `postmortems/2026/2026-12-10-pr730-keep-focus-on-a-card-s-move-button-after-its-move-menu-moves-it.md`: introduced this scroll; its intent was to bring the card into view, but it scrolled the focused control.
- [macro-inc/macro#4445](https://github.com/macro-inc/macro/pull/4445) `postmortems/2026/2026-07-02-pr4445-keep-label-edit-create-actions-in-view.md`: focus scrolled only an input and left its row clipped; scroll the container and focus with `preventScroll`.
- [macro-inc/macro#5754](https://github.com/macro-inc/macro/pull/5754) `postmortems/2026/2026-08-19-pr5754-re-aim-the-calendar-when-a-mention-repeats-its.md`: bring the target container into view, not the focused sub-control.
- [macro-inc/macro#13691](https://github.com/macro-inc/macro/pull/13691) `postmortems/2026/2026-12-04-pr13691-keep-the-highlighted-suggestion-in-view-in-a-short-split-or-command-k.md`: `scrollIntoView` only moves ancestors that scroll; the board and its lanes are both scroll containers, so the card's scroll reaches both.
