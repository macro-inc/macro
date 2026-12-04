---
pr: 9158
title: "fix(mobile): snap a drawer back open when its owner refuses a drag close"
date: 2026-10-30
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(mobile): snap a drawer back open when its owner refuses a drag close

[#9158](https://github.com/macro-inc/macro/pull/9158), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Found during Android offline and OTA qualification (MACRO-4347). On Android, swiping the incoming-share sheet down left the app blocked behind a blurred backdrop: Back and taps did nothing until the app was restarted.

A drag past the break point moves Corvu's drawer to its closed snap point and then asks to close. The Android share sheet refuses that request so it can ask "Discard this share?", which left the drawer open but parked off-screen behind its scrim.

## Fix

`MobileDrawer` now controls the active snap point. When a close request leaves the drawer open, it returns to the open snap point, so the sheet slides back into view under the confirmation. The snap point starts closed, as Corvu's own state does, so opening still slides in.

```
drag past break point ─▶ snap 0 + onOpenChange(false)
                          │
        owner keeps open ─┴─▶ MobileDrawer sets snap 1 ─▶ sheet back in view
```

## How it was found

_not recorded_

## Prevention

The stacked-sheets browser suite gains a scenario shaped like the share sheet: it drags the sheet down with touch input, checks the sheet is back in view under the confirmation, that Keep editing leaves it usable, and that Discard closes it. The new test fails on `main` (sheet 1.5% in view) and the suite passes with the fix.

## Prior art

_not recorded_
