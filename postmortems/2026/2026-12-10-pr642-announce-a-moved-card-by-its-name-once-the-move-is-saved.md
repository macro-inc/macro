---
pr: 642
title: "fix(crm): announce a moved card by its name once the move is saved"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/views/database-board-view.test.tsx"
  - "apps/web/src/features/database/views/database-board-view.tsx"
  - "apps/web/tests/functional/database-board-names/fixture.tsx"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr642-announce-a-moved-card-by-its-name-once-the-move-is-saved.md"
severity: user-facing
source: written
---

# fix(crm): announce a moved card by its name once the move is saved

[#642](https://github.com/macro-inc/macro-internal/pull/642).

## Symptom

On a pipeline board, a screen reader heard the first move after a page load as "Loading record moved to Demo." before "Town moved to Demo.". It also heard moves that never happened: a drop on a sorted board, which only asks to remove the sort, and a move the server refused, which puts the card back.

## Root cause

The board's live region named the card by rendering a second copy of its name. A company's or person's name comes from the host's mention renderer, which looks the name up each time it mounts, so the new copy first rendered its loading placeholder and the region spoke that. The region was also set as soon as the board handed the move to its host, before the host had saved it or the sort prompt had been answered, because the board had no way to learn the outcome.

## Fix

The board reads the name the card shows at the moment it moves, without hidden parts such as an avatar's initials or a placeholder still loading, and reads it before the move, since a board without a sort replaces the card in its new lane at once. A card with no readable name is announced as "Moved to <lane>.". The board's `onMove` now resolves whether the card moved: the board view resolves it with the save's answer, or with the sort prompt's choice, and settles a drop the prompt never answered as not moved. The board announces only when it resolves true. Each announcement is a new node, so the same words twice in a row are read again.

## How it was found

The first while walking a pipeline board's Move menu on dev with the live region recorded; the second while reviewing that fix.

## Prevention

View tests use the real board view with a name looked up on each mount, a move that moves the card at once, and saves the test answers itself. They record every announcement and check it is the name the card showed, that nothing is heard before the save answers, that a refused move (sent to its own lane so a wrong announcement reads differently) and a cancelled sort prompt are never heard, and that a confirmed one is. Each fails on the code before this fix. The board-names browser spec still passes.

## Prior art

- #626 (name pipeline records everywhere they appear): put the record's name in the move announcement by rendering it again, which brought the loading placeholder.
- #617 (pipeline phone views and board card names): named cards by their company or person.
- #629 (keep the Move menu's focus while a board refreshes): the Move menu path this announcement follows.
