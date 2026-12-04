---
pr: 3313
title: "fix(core): dismiss mention hover cards on scroll"
date: 2026-05-18
area: "core"
crates: []
paths:
  - "js/app/packages/core/component/HoverCard.tsx"
severity: user-facing
source: backfilled
---

# fix(core): dismiss mention hover cards on scroll

[#3313](https://github.com/macro-inc/macro/pull/3313), merged 2026-05-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Mention hover cards lingered on screen during scroll.

**Root cause:** Kobalte's `HoverCard` has exactly one mechanism that closes an already-open card — a global `pointermove` listener (`hover-card-root.tsx`'s `onHoverOutside`). Trigger-level `onPointerLeave` only calls `cancelOpening`, not close. So the close path is: user moves cursor → `pointermove` fires → listener checks the cursor is outside trigger/content/safe-polygon → schedule close.

Scrolling under a **static cursor** never fires `pointermove` (cursor coordinates don't change, even though elements under it do). `pointerenter`/`pointerleave` on triggers fire normally, but neither closes an open card. The card has no signal to dismiss until the user actually moves the mouse — and if the scroll happens to settle with the cursor over a different mention for >100ms (the open delay), a second card opens while the first lingers, since each HoverCard instance is independent.

**Fix:**
- Window-level `scroll` capture listener that closes the card — substitutes for the missing `pointermove` signal.
- Module-level registry of open top-level cards so opening a new one closes any others — defense-in-depth for the cross-instance case.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
