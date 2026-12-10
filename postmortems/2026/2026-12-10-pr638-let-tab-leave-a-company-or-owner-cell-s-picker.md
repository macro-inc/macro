---
pr: 638
title: "fix(crm): let Tab leave a Company or Owner cell's picker"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/block-database/database-mentions.test.tsx"
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/database/components/grid-cell.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/useMenuKeyboardNavigation.ts"
  - "apps/web/tests/functional/database-entity-cell-tab.spec.ts"
  - "apps/web/tests/functional/database-entity-cell-tab/fixture.tsx"
  - "apps/web/tests/functional/database-entity-cell-tab/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-10-pr638-let-tab-leave-a-company-or-owner-cell-s-picker.md"
severity: user-facing
source: written
---

# fix(crm): let Tab leave a Company or Owner cell's picker

[#638](https://github.com/macro-inc/macro-internal/pull/638).

## Symptom

In a pipeline's table, Tab and Shift+Tab move from cell to cell and open each cell's editor, but inside the Company and Owner editors they did nothing; only Escape left, so a keyboard user was stuck in those cells. Every single-value reference cell in a Macro database behaved the same way.

## Root cause

A reference cell's picker is the shared mention menu, which listens for keys on the document in the capture phase and maps Tab and Shift+Tab to moving its highlight, stopping the event, so the cell's editor never saw them. The grid's host API already let a picker choose with a Tab direction (`onSelect(mention, direction)`), and the grid cell tests drove it with a stand-in picker that did so; the real menu never did, and the stand-in hid that. Once Tab could choose, a second defect showed in Chromium: choosing removed the focused editor while the menu was still open, the menu's document `focusout` closed it as if dismissed, and that close took focus back to the cell after the grid had opened the next one.

## Fix

The menu takes an optional Tab handler and passes it the item Tab would choose: the highlighted one once a search is typed or the highlight has moved by key or pointer, the same rule a select cell's Tab follows; Tab while an input method composes is left alone. The database picker passes the handler only for reference cells: a chosen entry is saved and the grid moves on, otherwise the cell keeps its value and the grid moves on. A reference cell closes its picker before its editor. Menus without a handler keep moving the highlight.

## How it was found

A keyboard walk of a pipeline table on dev, tracing Tab from the grid toward a failed save's notice.

## Prevention

Mention menu tests check what Tab chooses (typed search, arrowed or hovered highlight, a cleared search, composing text) and that a menu without a handler still moves its highlight; picker and grid cell tests check the save-and-move and keep-and-move paths; a browser test with real grid cells checks that focus lands in the next cell's editor after Tab chooses, which fails with the old close order. Each fails without its fix.

## Prior art

- #7353 (Macro Databases, end to end): added `onSelect(mention, direction)` for Tab, tested only with a stand-in picker.
- #9162 (edit reference cells as an @ mention in a text box): moved reference cells onto the shared mention menu, whose Tab moves its highlight.
- #7579 (select the last option on initial ArrowUp): the select picker's keyboard rules this matches.
- #629 (keep the Move menu's focus while a board refreshes): focus taken back by a close that fired after the next control was focused.
