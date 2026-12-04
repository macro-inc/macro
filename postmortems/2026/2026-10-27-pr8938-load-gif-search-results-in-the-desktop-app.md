---
pr: 8938
title: "fix(desktop): load GIF search results in the desktop app"
date: 2026-10-27
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/index.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): load GIF search results in the desktop app

[#8938](https://github.com/macro-inc/macro/pull/8938), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

The desktop and mobile apps route every `fetch` through the Tauri HTTP
plugin, whose scope only allows Macro hosts. Requests to the KLIPY API were
rejected, so the GIF picker always showed "Couldn't load GIFs". KLIPY allows
any origin and its terms require requests to come from the user's browser.

## Fix

Send requests to `api.klipy.com` through the webview's own `fetch`, like
local dev server requests. This is frontend-only, so it ships without a
native release.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
