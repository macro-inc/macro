---
pr: 629
title: "fix(crm): keep the Move menu's focus while a board refreshes"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "postmortems/2026/2026-12-10-pr629-keep-the-move-menu-s-focus-while-a-board-refreshes.md"
severity: user-facing
source: written
---

# fix(crm): keep the Move menu's focus while a board refreshes

[#629](https://github.com/macro-inc/macro-internal/pull/629).

## Symptom

On a pipeline board, a card's Move menu lost keyboard focus every few seconds while it was open: the highlighted lane went blank, the arrow keys and Enter did nothing, and Escape left focus on the page instead of the Move button. Macro database boards did the same whenever a row changed.

## Root cause

`DatabaseBoard`'s `lanes()` memo builds new lane objects whenever rows or the board layout change, and a pipeline refreshes its rows about every five seconds. The Move menu listed those lanes with `For`, which keys items by object, so every refresh replaced each menu item, the focused one included.

## Fix

The menu renders its items with `Key` keyed by the lane's key, reading the latest lane through an accessor, the way the board already keys its columns and cards. An open menu keeps its items and focus, and a renamed lane updates in place.

## How it was found

A dev walk of #617 on a pipeline board, pressing the Move menu with the keyboard while the rows refreshed.

## Prevention

`database-board.test.tsx` opens a card's Move menu, focuses a lane, refreshes the rows and renames the lane, and checks the same item keeps focus and shows the new name; it fails with `For`.

## Prior art

- [#14146](https://github.com/macro-inc/macro/pull/14146): the mute menu listed rebuilt choices with `For` and lost focus on each row refresh; keyed by id with `Key`, the same fix.
- [#12189](https://github.com/macro-inc/macro/pull/12189): a catalog refresh rebuilt provider groups as new objects and moved focus off the selected model; key picker lists by stable identity.
- [#13769](https://github.com/macro-inc/macro/pull/13769), [#610](https://github.com/macro-inc/macro-internal/pull/610): keys that change on refresh remounted open surfaces and dropped focus; refreshes must not remount what the user is using.
