---
pr: 1474
title: "fix(splits): keep a split's keys working after switching its view"
date: 2026-12-14
area: "splits"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/app/sidebar-next/view-switcher.tsx"
  - "apps/web/src/components/app/sidebar-next/view-switcher.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: written
---

# fix(splits): keep a split's keys working after switching its view

[#1474](https://github.com/macro-inc/macro/pull/1474).

## Symptom

After a split was switched to another view from its title menu, the split
still looked active but its list keys (`j`/`k`, arrows, tab keys) did
nothing until the next click inside it. It happened on some switches and
not others.

## Root cause

Choosing a destination replaces the view, and the menu's trigger with it.
While the menu is open the active hotkey scope sits at `global`. On close,
Kobalte returned focus to the trigger. When the trigger had already
unmounted, focus fell on the page, no `focusin` reached the split's scope,
and the active scope stayed at `global`. Whether the trigger was gone by
then depended on when the navigation committed. Views that focus their own
list on mount (Mail) recovered; Notifications, Tasks and Chat did not.

## Fix

`view-switcher.tsx` passes `onCloseAutoFocus`. When the trigger is
detached as the menu closes, it focuses this split's own panel, which
makes the split's scope active again. When the trigger is still mounted,
Kobalte's own return already lands in the split and is left alone.

## How it was found

A user report of list keys failing in one split. Reproduced in a local
stack by switching a Tasks split to Notifications from its title menu and
reading the hotkey scope tree: the active scope was `global` with focus
on `<body>`.

## Prevention

`view-switcher.test.tsx` switches a split's view in place through the
menu and requires the next `j` to reach the split's command. It fails
without the fix.

## Prior art

- #542: Kobalte returned focus to a menu item that had unmounted; fixed
  with `onCloseAutoFocus`.
- #12728: a removed trigger left no place to restore focus; saved-view
  controls return focus to the containing split.
- #5843: sidebar focus switched the active scope to `global`; sidebar made
  scope-neutral.
