---
pr: 8839
title: "fix(mobile): let a tap inside a stacked sheet press its controls"
date: 2026-10-26
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(mobile): let a tap inside a stacked sheet press its controls

[#8839](https://github.com/macro-inc/macro/pull/8839), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Since #8709, tapping **Delete** in the delete confirmation that opens over the calendar event sheet on a phone does nothing, both for your own event and for "Delete your copy". #8709 made every `MobileDrawer` swallow the rest of a tap that corvu reports as outside it. The confirmation is opened through `useImperativeDialog`, whose owner sits above the event sheet's drawer, so it lives in its own dismiss stack. A tap on it is therefore "outside" the event sheet. The sheet's owner refuses to close while the confirmation is open, but the guard was already installed and cancelled the tap's click on Delete in the window capture phase.

## Fix

`MobileDrawer` now swallows the rest of a tap only when the drawer really closed. After an outside pointer that corvu will act on, a microtask checks whether the drawer was unmounted or its open state is now false. That state is the controlled `open` prop, or the drawer's own state when uncontrolled, tracked through `onOpenChange`. The microtask runs after corvu's close request and the owner's reaction, and before the tap's compatibility `mousedown`/`mouseup`/`click`.

```
tap on a stacked confirmation ──► event sheet: outside pointer ──► owner keeps it open ──► no swallow ──► Delete pressed
tap on a sheet's scrim        ──► top sheet closes (or unmounts)                        ──► swallow   ──► nothing underneath pressed
```

Reading `props.open` alone would not do: event details are rendered with a literal `open` inside a `<Show>` and close by unmounting, which is one of #8709's original cases. That case is covered by the disposal check.

## How it was found

_not recorded_

## Prevention

The stacked-sheets browser suite gains a tap on a control inside each stacked sheet: Add Priya in Add guests, All events in RSVP scope, Delete in the delete confirmation, and Gmail in Connect email. The fixture's sheets get those controls. Only the delete confirmation case failed before the fix.

## Prior art

_not recorded_
