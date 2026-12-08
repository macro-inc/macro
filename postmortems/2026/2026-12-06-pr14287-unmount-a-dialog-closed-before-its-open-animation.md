---
pr: 14287
title: "fix(web): unmount a dialog closed before its open animation starts"
date: 2026-12-06
area: "web"
crates:
  - "apps/web"
paths:
  - "apps/web/src/index.css"
  - "apps/web/src/features/block-pptx/browser-test/fixture.tsx"
  - "apps/web/src/features/block-pptx/browser-test/pptx-dialog-close.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(web): unmount a dialog closed before its open animation starts

[#14287](https://github.com/macro-inc/macro/pull/14287).

## Symptom

A dialog that animates open, closed in the frame it opened (a fast Escape),
stayed on screen as an invisible layer for the length of its open animation
(120 to 160ms): the next click did nothing.

## Root cause

The same as [#14265](https://github.com/macro-inc/macro/pull/14265)'s, in the
dialog utilities it didn't cover. solid-presence, under Kobalte's dialogs,
records the layer's animation name on `animationstart`. A dialog closed
before that event looked as if it had started an exit animation, so Presence
kept it mounted until the open animation ended. While mounted, the scrim
covered the page and the modal kept `pointer-events: none` on the body.

## Fix

The shared `dialog-overlay-open-animation`, `dialog-content-open-animation`
and `dialog-fullscreen-open-animation` utilities set `animation: none` on
`[data-closed]`, as #14265 did for `menu-open-animation`. Presence sees no
animation when the dialog closes and unmounts it at once. No dialog has an
exit animation this cuts short.

## How it was found

#14265's review noted dialogs share the open-animation pattern. The
presentation editor's dialogs turned out not to animate (none passes
`animate` to the shared `Dialog`), so they never hit it; a shared `Dialog`
with `animate`, mounted in the presentation browser fixture, reproduced it:
still mounted with the page inert after Escape in the opening task.

## Prevention

`pptx-dialog-close.browser.e2e.ts` opens and closes a dialog in one task and
checks that no dialog or scrim is left, the body takes pointer events, and the
next click selects a shape: once for the editor's SmartArt dialog and once for
an animated shared `Dialog` (the fixture's `openAnimatedDialog`). The animated
case failed every run before the fix.

## Prior art

- [#14265](https://github.com/macro-inc/macro/pull/14265): the same root cause
  in menus, fixed in `menu-open-animation` only; this applies it to the dialog
  utilities.
- [#8709](https://github.com/macro-inc/macro/pull/8709): a sheet's scrim
  removed too early let its dismissing tap fall through; the opposite failure
  (unmounting too soon), so its fix doesn't apply.
