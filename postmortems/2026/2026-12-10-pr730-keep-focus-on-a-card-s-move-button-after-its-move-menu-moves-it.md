---
pr: 730
title: "fix(crm): keep focus on a card's Move button after its Move menu moves it"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/components/kanban/kanban-board-types.ts"
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/views/database-board-view.test.tsx"
  - "apps/web/src/features/database/views/database-board-view.tsx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr730-keep-focus-on-a-card-s-move-button-after-its-move-menu-moves-it.md"
severity: user-facing
source: written
---

# fix(crm): keep focus on a card's Move button after its Move menu moves it

[#730](https://github.com/macro-inc/macro-internal/pull/730).

## Symptom

On a pipeline board, moving a card with its Move menu dropped keyboard focus to the page, so the next Tab started again from the top. The same happened when a refused move put the card back, and when the sorted board's "Remove sort to arrange cards manually?" prompt closed, whether by Remove sort, Cancel or Escape.

## Root cause

A move takes the card out of one lane and mounts a new card in another. The old card's Move button and its open menu are disposed with it, and nothing told focus where the card went. The sort prompt opens from the menu's item. In a browser the menu finishes its closing animation while the prompt is open, so when the prompt closes it hands focus back to an item that is gone.

## Fix

Focus follows the card. The board keeps each card's Move button. When a focused or open one unmounts and its card is now in another lane, focus moves to the card's new Move button. On desktop, the kanban board first scrolls an offscreen card into view through a new `revealCard` control; a phone stays on the lane it shows. A card scrolled out of view in its own lane is not followed, and focus is only taken while nothing else holds it. The sort prompt hands focus to the card when it was opened from the Move menu; after a drag, the prompt's own return is kept.

## How it was found

A dev walk of the board's move announcements, using the Move menu from the keyboard.

## Prevention

The board view tests hold menus and dialogs in their closing animation the way a browser does, and finish each animation in the browser's order. They cover a Move-menu move and its refusal, the sort prompt's Remove sort, Cancel and Escape, and a focused Move button that goes while its card stays in its lane. On the code before this fix, the move and the three prompt cases fail. With only the prompt's hand-off removed, the three prompt cases fail. The first version of this fix, which followed any unmounted button, fails the last case; an independent review caught that version scrolling a lane back to a focused card on every scroll. jsdom mounts every card in a lane, so that test reaches the same path by turning editing off and on instead of scrolling.

## Prior art

- [#542](https://github.com/macro-inc/macro-internal/pull/542) `postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`: a dialog opened from a menu item lost focus with the item; `returnFocusTo` gives it a target that still exists. The board can't import CRM's helper, so it hands off through its own controls.
- [#629](https://github.com/macro-inc/macro-internal/pull/629) `postmortems/2026/2026-12-10-pr629-keep-the-move-menu-s-focus-while-a-board-refreshes.md`: the same Move menu lost focus when a refresh remounted its items; whatever remounts what the user is on must carry focus along.
- [#646](https://github.com/macro-inc/macro-internal/pull/646) and [#666](https://github.com/macro-inc/macro-internal/pull/666): when the control that had focus goes, the table moves focus to the cell in its place; this is the board's equivalent.
- [#597](https://github.com/macro-inc/macro-internal/pull/597) and [#588](https://github.com/macro-inc/macro-internal/pull/588): keyboard focus lost when the focused control is replaced during a save.
- [#12772](https://github.com/macro-inc/macro/pull/12772) `postmortems/2026/2026-12-01-pr12772-let-any-held-merge-close-return-focus-document.md`: a dialog whose opener is gone hands focus to the surface the user was on.
- [#228](https://github.com/macro-inc/macro/pull/228) `postmortems/2025/2025-11-20-pr228-return-focus-after-delete-modal-close-better.md`: return focus after a modal closes, choosing the target by what still exists.
