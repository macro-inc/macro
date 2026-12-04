---
pr: 8709
title: "fix(mobile): keep a sheet's dismissing tap from pressing what it covered"
date: 2026-10-24
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/index.html"
  - "apps/web/src/components/app/mobile/browser-test/playwright.config.ts"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/vite.config.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(mobile): keep a sheet's dismissing tap from pressing what it covered

[#8709](https://github.com/macro-inc/macro/pull/8709), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On a phone, a tap on a dimmed sheet to close the sheet on top also pressed the control under it. With Connect email open over Settings → Email, tapping the dimmed Settings sheet opened **Remove inbox** for the inbox under the finger, or went **Back** to the Settings root. The same tap also leaked through two other sheets: the event delete confirmation, onto the event details beneath it, and event details, onto the calendar under its own backdrop.

Neither #8679's nested dismiss layer nor #8670's scrim is the cause by itself. corvu dismisses a drawer during the tap's `pointerup` (Connect email) or `pointerdown` (the Settings sheet's own strategy, which only applies while it is the top layer). Most sheets stay mounted while they slide out, so the rest of the tap lands on their scrim. A sheet that its owner unmounts as it closes takes the scrim away in the middle of the tap, and the tap's compatibility `mousedown`/`mouseup`/`click` are hit-tested against whatever was underneath:

- `openDialog`'s host disposes a dismissed dialog synchronously. Connect email has used it since #8679, and the event delete confirmation uses `useImperativeDialog`.
- Event details is rendered `open` inside a `<Show>` that drops it on close.

#8670 put the scrim above the sheet beneath, and that is what made the leak land on the Settings sheet's own controls. Before #8670, the Settings sheet sat above the scrim, so the tap pressed the control directly.

## Fix

`MobileDrawer` now swallows the rest of a tap that dismisses it. When corvu reports an outside pointer that will dismiss (not default-prevented), the drawer adds capture-phase listeners on `window`. They cancel the trusted `mousedown`, `mouseup` and `click` that belong to that tap, and remove themselves at the tap's click, the next `pointerdown` or a key press.

```
pointerdown/up ──► scrim ──► corvu dismisses ──► owner unmounts sheet + scrim
mousedown/up, click ──► (hit-tested on what was under the scrim) ──► swallowed
```

Every phone sheet gets this, `@ui` `Dialog` and `ConfirmDialog` included, however its owner tears it down.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/browser-test/fixture.tsx`
- `apps/web/src/components/app/mobile/browser-test/index.html`
- `apps/web/src/components/app/mobile/browser-test/playwright.config.ts`
- `apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts`
- `apps/web/src/components/app/mobile/browser-test/vite.config.ts`

## Prior art

_not recorded_
