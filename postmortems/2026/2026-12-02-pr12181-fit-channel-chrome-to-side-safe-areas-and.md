---
pr: 12181
title: "fix(mobile): fit channel chrome to side safe areas and floating chrome"
date: 2026-12-02
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.tsx"
  - "apps/web/src/components/app/mobile/browser-test/side-safe-area.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/side-safe-area.html"
  - "apps/web/src/components/app/mobile/browser-test/side-safe-area.tsx"
  - "apps/web/src/features/channel/Channel/ScrollToBottomOverlay.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/lib/core/component/CustomScrollbar.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): fit channel chrome to side safe areas and floating chrome

[#12181](https://github.com/macro-inc/macro/pull/12181), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

On a foldable phone folded shut, the screen has a side safe area: a column the app frame pads off for the clock and camera. Three pieces of channel chrome didn't account for it, and one affected every phone:

- The top fade stopped at the pane edge. The column next to it stayed the frame's flat colour, so a lighter band showed beside the fade.
- The jump-to-latest button added the safe area a second time, even though the pane already sits inside the frame's padding. It ended up 84px further left than the pane's gutter.
- On every phone, the channel scroll bar ran the full height of the scroller, under the floating header and down past the composer and dock.

## Fix

The fade inside the pane can't paint the column because panes clip their content. Split panes also contain `fixed` descendants. So when a fade reaches a side safe area, a second fade is portaled into the app root and placed over the column at the fade's measured position:

```
 frame (pr: --safe-right)
 ┌──────────────── pane ───────────────┬─ column ─┐
 │ ░░░░░░ top fade (in pane) ░░░░░░░░░░│░░░░░░░░░░│ <- column fade, portaled to #root,
 │                                     │          │    placed from the fade's rect
```

- **Hiding with its pane.** The portaled column follows the pane's activity, the way floating chrome does (split panel and float region scope). A list parked under its detail, a pane swiped into the background, or a parked split draws no column.
- **Staying in place.** It re-measures when the fade resizes (its own `ResizeObserver`) or moves (floating-ui's `autoUpdate` layout-shift and window resizes): folding, padding that swaps sides when the phone turns over. It places the column where the pane rests, undoing a swipe's sideways transform, since a pane a swipe reveals is measured before that transform clears.
- **Stacking.** It sits in `#root`, so sheets and menus portaled to the body draw over it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx`
- `apps/web/src/components/app/mobile/browser-test/side-safe-area.browser.e2e.ts`
- `apps/web/src/components/app/mobile/browser-test/side-safe-area.html`
- `apps/web/src/components/app/mobile/browser-test/side-safe-area.tsx`
- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
