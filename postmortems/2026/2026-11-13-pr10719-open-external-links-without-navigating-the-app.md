---
pr: 10719
title: "fix(desktop): open external links without navigating the app page"
date: 2026-11-13
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
severity: user-facing
source: enriched
---

# fix(desktop): open external links without navigating the app page

[#10719](https://github.com/macro-inc/macro/pull/10719), merged 2026-11-13.

## Symptom

Opening an external link in the desktop app could disconnect a live call or trigger a leave-page prompt that blocked the app.

## Root cause

`openExternalUrl` in `url.ts` opened the URL in the current page. Chromium ran `beforeunload` before the native navigation hook cancelled the navigation.

## Fix

The desktop helper requests a new window, which the native hook sends to the system browser. The app document stays loaded, and mobile continues using its supported navigation path.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/url.test.ts` updates platform-specific link handling coverage.

## Prior art

None found.
