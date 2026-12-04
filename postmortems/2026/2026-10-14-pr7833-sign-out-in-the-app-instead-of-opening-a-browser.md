---
pr: 7833
title: "fix(desktop): sign out in the app instead of opening a browser"
date: 2026-10-14
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/auth/logout.test.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): sign out in the app instead of opening a browser

[#7833](https://github.com/macro-inc/macro/pull/7833), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sign out sent the webview to the FusionAuth logout URL. In the Tauri shell that is an off-origin navigation, so the navigation plugin cancels it and hands the URL to the system browser — a stray browser tab opens and the app stays on the signed-in screen until the next launch.

Take the path mobile already used, on every Tauri platform: end the provider session with a background request and route the webview to `/login` in place.

Tested: `bun run test src/lib/core/auth/logout.test.ts` (new case covers the Tauri branch) and `bunx tsc --noEmit`. I could not build and click through the Tauri desktop shell on this machine.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/auth/logout.test.ts`

## Prior art

_not recorded_
