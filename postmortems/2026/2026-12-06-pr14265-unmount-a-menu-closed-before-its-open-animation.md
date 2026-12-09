---
pr: 14265
title: "fix(web): unmount a menu closed before its open animation starts"
date: 2026-12-06
area: "web"
crates:
  - "apps/web"
paths:
  - "apps/web/src/index.css"
  - "apps/web/src/features/block-pptx/browser-test/pptx-context-menus.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(web): unmount a menu closed before its open animation starts

[#14265](https://github.com/macro-inc/macro/pull/14265), merged 2026-12-06.

## Symptom

A click right after closing a menu with Escape did nothing. Closing a
right-click menu as it appeared and clicking within about 120ms left the
click on no element, so the shape under it was not selected; a second
right-click then found the old menu, which vanished under it.

## Root cause

solid-presence, which Kobalte's menus and popovers use, records the layer's
animation name on `animationstart`. A menu closed before that event (in its
first frame) looked as if it had started an exit animation, so Presence kept
it mounted, "hiding", until the 120ms `menu-open-animation` ended. A modal
context menu keeps `pointer-events: none` on the body until it unmounts, so
clicks in that window landed on `<html>`.

## Fix

The shared `menu-open-animation` utility sets `animation: none` on
`[data-closed]`. Presence then sees no animation when the menu closes and
unmounts it at once. No menu in the app has an exit animation that this cuts
short.

## How it was found

The presentation browser suite's first Main Tests run on `main` failed the
context-menu and Picture Format tests on a missing selection. The traces
showed Escape and the next click about 50ms apart; instrumenting the page
showed the closed menu still mounted with the body's pointer events off.

## Prevention

`pptx-context-menus.browser.e2e.ts`: "a menu closed as it opens lets the next
click through at once" and "a ribbon menu closed as it opens is gone at once"
open and close a menu in one task and check it is gone and the page takes the
next click. Both failed every run before the fix.

## Prior art

None found in `postmortems/` or merged fix PRs.
