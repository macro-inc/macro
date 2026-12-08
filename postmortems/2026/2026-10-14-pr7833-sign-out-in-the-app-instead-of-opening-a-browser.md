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
source: enriched
---

# fix(desktop): sign out in the app instead of opening a browser

[#7833](https://github.com/macro-inc/macro/pull/7833), merged 2026-10-14.

## Symptom

Signing out in the desktop app opened an external browser tab and left the app on the signed-in screen.

## Root cause

In `lib/core/auth/logout.ts`, desktop sent the webview to the provider logout URL. The Tauri navigation plugin redirected off-origin navigation to the system browser.

## Fix

Use the in-app logout branch on all Tauri platforms. End the provider session in a background request and navigate the webview to login.

## How it was found

_not recorded_

## Prevention

Add the Tauri background logout case to `lib/core/auth/logout.test.ts`.

## Prior art

None found.
