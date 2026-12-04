---
pr: 8670
title: "fix(mobile): dim the sheet beneath a stacked phone sheet"
date: 2026-10-23
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(mobile): dim the sheet beneath a stacked phone sheet

[#8670](https://github.com/macro-inc/macro/pull/8670), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On a phone, Add guests in the event details drawer opens a sheet over the drawer. The sheet showed two drag handles stacked together at its top: its own, and the drawer's peeking out above it. The drawer's header buttons (close, copy, download, forward, edit, delete) peeked out too, fully bright, when the drawer was the taller of the two.

The cause is not specific to Add guests. `MobileDrawer` put its scrim on the overlay layer (`z-modal-overlay`), below every sheet (`z-modal`). So a sheet opened from another sheet dimmed the page but left the sheet beneath bright on top of its own scrim. The RSVP scope sheet and the delete confirmation have the same stacking. They look less wrong only because they are short. Under the RSVP sheet the drawer's buttons were also still live: tapping the drawer's Edit button while choosing This event / All events opened the composer.

## Fix

Every other modal layer in the app already puts its scrim on the same layer as its content: `@ui` Dialog ("Every floating dialog dims the page behind it with the shared scrim"), the Launcher, the media viewer and the mobile create menu all use `z-modal` for both. That is the precedent followed. With the scrim and the sheet on one layer, document order decides, and each sheet's portal renders its scrim before its content:

```
before                                    after (all on z-modal, document order)
z-modal    details drawer, Add guests     details drawer
z-modal-overlay  both scrims              details scrim  (under the drawer)
                                          Add guests scrim  (dims the drawer)
                                          Add guests sheet
```

A single sheet looks and behaves as before. A stacked sheet now dims and blurs the sheet beneath it with the rest of the page, so only the top sheet's handle stands out, and a tap on the sheet beneath lands on the scrim and dismisses the top sheet, as a tap anywhere else outside it does.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
