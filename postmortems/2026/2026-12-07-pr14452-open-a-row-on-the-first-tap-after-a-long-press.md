---
pr: 14452
title: "fix(mobile): open a row on the first tap after a long press and a scroll"
date: 2026-12-07
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/browser-test/long-press-tap.browser.e2e.ts"
  - "apps/web/src/lib/core/directive/touchHandler.ts"
  - "apps/web/src/lib/core/mobile/usePreserveFocusOnButtonTaps.ts"
  - "postmortems/2026/2026-12-07-pr14452-open-a-row-on-the-first-tap-after-a-long-press.md"
severity: user-facing
source: written
---

# fix(mobile): open a row on the first tap after a long press and a scroll

[#14452](https://github.com/macro-inc/macro/pull/14452), opened 2026-12-07.

## Symptom

On a touch layout, after long-pressing a row in a virtualized list (Home,
Notifications, Mail) and closing its action drawer, a scroll that no finger on
the list started (wheel, trackpad, keyboard, a scroll the app makes) left every
row click-through: the next tap landed on the scroller and opened nothing, and
only a second tap opened the row.

## Root cause

`touchHandler` called `stopPropagation()` on the touchend that ends a long
press, to keep the release from counting as a tap. virtua's scroll observer
marks a touch as in progress on its scroller's touchstart and clears it on
touchend; it never saw that touchend, so it kept treating the list as touched.
While it thinks a touch is on, it never reports the end of a scroll, so after
the next scroll it left its rows at `pointer-events: none` until another touch
reached the list. A finger scroll hid the bug because its own touchend cleared
the flag.

## Fix

The long press's release is still cancelled with `preventDefault()`, which is
what keeps it from becoming a click, but it now bubbles, so every ancestor that
follows a touch (virtua, swipe rows, the edge swipe, scroll intent) sees it end.
The window-level focus keeper that re-dispatches button taps now skips a
touchend another handler already cancelled, so a long press on a pill in a
keyboard-safe strip is still not a tap. The unused `onShortTouch` option, the
only other place a propagated release could have been read as a tap, is gone.

## How it was found

A dev walk at phone width with touch emulation, reproduced on dev in Home and
Notifications with a wheel scroll between the long press and the tap.

## Prevention

`long-press-tap.browser.e2e.ts` long-presses a real Mail row in the real
virtualizer, dismisses the drawer, scrolls the list without a touch and checks
the first tap opens a row; it fails on the previous handler.

## Prior art

- [#11493](https://github.com/macro-inc/macro/pull/11493): the long press already had to clear the row press itself because it consumed the touch; listeners that follow a touch must still see it end.
- [#3382](https://github.com/macro-inc/macro/pull/3382): the swipe-back container is driven by touch events and relies on seeing a touch end.
