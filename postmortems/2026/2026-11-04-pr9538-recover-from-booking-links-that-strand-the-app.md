---
pr: 9538
title: "fix(desktop): recover from booking links that strand the app"
date: 2026-11-04
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/macroAppUrl.test.ts"
  - "apps/web/src/lib/core/util/macroAppUrl.ts"
  - "apps/web/src/lib/tauri/macroLinkInterceptor.test.ts"
  - "apps/web/src/lib/tauri/navigation.test.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "apps/web/src/routes/public-booking-shell.test.tsx"
  - "apps/web/src/routes/public-booking-shell.tsx"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/scheme.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(desktop): recover from booking links that strand the app

[#9538](https://github.com/macro-inc/macro/pull/9538), merged 2026-11-04.

## Symptom

Opening a booking receipt in the native desktop app could show a load failure with no way back to the app.

## Root cause

The native link bridge dropped the receipt token in the fragment. Booking routes were outside split history and exposed their app exit only on native mobile.

## Fix

Carry fragments through `parseInternalAppLink` and the native navigation bridge. Expose an app exit for native desktop booking routes.

## How it was found

_not recorded_

## Prevention

Added fragment and shell cases in `macroAppUrl.test.ts`, `macroLinkInterceptor.test.ts`, and `public-booking-shell.test.tsx`.

## Prior art

None found.
