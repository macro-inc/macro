---
pr: 11080
title: "fix(soup): keep dialogs a row's context menu opens"
date: 2026-11-17
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/soup/SoupEntityActionsMenu.tsx"
  - "apps/web/src/features/soup/SoupEntityContextMenu.test.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): keep dialogs a row's context menu opens

[#11080](https://github.com/macro-inc/macro/pull/11080), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Choosing Share, Remind me or Move to folder from a list row's context menu
(the mail list, and every other list that uses the shared row menu) opened
the dialog or picker and closed it at once, so none of the three could be
used from a row. The same actions work from a detail header's subject menu.

The row menu dismissed itself after every item settled, with a synthetic
Escape on `document` (`dismissContextMenu`). These items open their dialog
synchronously and settle before Kobalte's own close-on-select timeout, so by
then the dialog is the top dismissable layer and takes the Escape. The same
late dismissal also:

- closed the dialog of a custom mute duration (Mute → Custom…), and
- closed the row's menu when it was opened again while an earlier item was
  still saving (Favorite, then Unfavorite right away), because the earlier
  item's dismissal arrived after the second menu was open.

## Fix

- `SoupEntityActionsMenu` no longer calls `onActionComplete` after plain
  items or passes it to the mute submenu. Kobalte already closes the menu
  when one of those is selected. The callback is still passed to embedded
  pickers (`menuItem`, the tag submenu), which keep the menu open while in
  use and need the host to close it when they finish: that is what the row
  menu's dismissal was added for, and it is unchanged. The subject menu
  (`SplitLabel`) already wires it this way.
- The action now runs under `fireAndForget`. Before, it was awaited only so
  the callback could be called afterwards. It runs inside a small async
  wrapper, so an item that throws synchronously is reported the same way as
  one that rejects, and the menu still closes.
- `SoupEntityContextMenu.test.tsx` renders the real row menu: Kobalte, the
  real actions menu and `dismissContextMenu`, with a stand-in action list.
  It checks that:
  - a dialog an item opens stays open;
  - the custom mute dialog stays open;
  - a menu reopened while an earlier item is saving stays open;
  - an item that throws still closes the menu;
  - an embedded picker still closes the menu.

  The first three fail without the fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/soup/SoupEntityContextMenu.test.tsx`

## Prior art

_not recorded_
