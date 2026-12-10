---
pr: 501
title: "fix(menus): fit the @ menu above the input and show menu scrollbars"
date: 2026-12-10
area: "menus"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/component/ScrollArea.tsx"
  - "apps/web/src/lib/core/component/CustomScrollbar.tsx"
  - "apps/web/src/lib/core/component/ContextMenu.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/components/Select.tsx"
severity: user-facing
source: written
---

# fix(menus): fit the @ menu above the input and show menu scrollbars

[#501](https://github.com/macro-inc/macro-internal/pull/501).

## Symptom

On a short window, typing `@` in a composer near the bottom of the screen (the
agent chat input) opened a menu that covered the text being typed.

## Root cause

`floatWithSelection`'s size middleware sets the menu's `max-height` to the room
beside the caret, but the menu's grouped list had no way to shrink or scroll.
Its content overflowed the capped box, and with the menu placed above the
caret, the overflow ran down over the input.

## Fix

The menu and its surface are flex columns, and the grouped list and the
view-all virtualized list take `min-h-0` with `overflow-y-auto`, so the list
shrinks to the capped height and scrolls. A menu that fits is unchanged.
Because scrollbars are hidden app-wide, the shared menus now put their list
in `MenuScrollArea`, whose bar stays shown while the list overflows.

## How it was found

User report, in general terms; reproduced in a headless browser with a
composer at the bottom of a 900×420 window, where the menu's surface measured
441px inside a 347px box and covered the caret.

## Prevention

None added: the check needs a real browser layout, and no CI-wired suite
mounts a composer. Before/after captures are linked from the PR.

## Prior art

- [macro#8759](https://github.com/macro-inc/macro/pull/8759) (`postmortems/2026/2026-10-24-pr8759-open-typeahead-menus-where-their-whole-list-fits.md`): same positioning code; choose the side from the menu's full height.
- [macro#8813](https://github.com/macro-inc/macro/pull/8813) (`postmortems/2026/2026-10-25-pr8813-keep-the-gif-picker-visible-on-mobile.md`): a capped menu must size or scroll its inner content to the cap, not only its outer box.
- [macro#9370](https://github.com/macro-inc/macro/pull/9370) (`postmortems/2026/2026-11-03-pr9370-restore-media-and-improve-composer-pickers.md`): pickers landing outside the viewport and selected rows scrolling out of sight.
