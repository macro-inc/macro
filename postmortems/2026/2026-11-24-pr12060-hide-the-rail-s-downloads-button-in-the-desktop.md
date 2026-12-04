---
pr: 12060
title: "fix(sidebar): hide the rail's Downloads button in the desktop app"
date: 2026-11-24
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/footer-actions.test.tsx"
  - "apps/web/src/components/app/sidebar-next/footer-actions.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(sidebar): hide the rail's Downloads button in the desktop app

[#12060](https://github.com/macro-inc/macro/pull/12060), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The sidebar rail's **Downloads** button opens Settings → Downloads, whose job is the desktop installers. In the desktop app, Macro is already installed: the page there shows only the phone app's QR codes, so the rail button is noise.

Task: https://macro.com/app/task/01a20f5f-7fa2-72cd-97fe-077e7225d57c

## Fix

- `footer-actions.tsx`: `DownloadsButton` also requires `!isDesktopPlatform()` (the existing helper in `@core/util/platform`). The gate stays in the button, not in `useSettingsTabAvailable`, because that hook also decides the Settings nav.
- Kept on desktop, on purpose:
  - the **Downloads** tab in Settings and its URL (`/app/settings/downloads`), which show the phone app QR codes. It is the only place in the desktop app to get the phone app.
  - Settings search's "Get the mobile app". "Download the desktop app" was already hidden on desktop.
- No other desktop entry point exists. The help menu and command palette have no Downloads item.
- Browsers keep the rail button. Phones, tablets and the iOS/Android apps have no rail and no Downloads page, so they don't change.
- `footer-actions.test.tsx`: a new test checks the button shows in a browser and opens Settings → Downloads, and stays hidden in the desktop app and on touch. The desktop case fails without the fix.
- `docs/agent-guide/settings.md` now describes the rail button as browser-only.

This is a frontend-only change. It ships to the desktop app over the air and needs no native release.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/sidebar-next/footer-actions.test.tsx`

## Prior art

_not recorded_
