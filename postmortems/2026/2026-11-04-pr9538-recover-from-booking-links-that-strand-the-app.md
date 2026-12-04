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
source: backfilled
---

# fix(desktop): recover from booking links that strand the app

[#9538](https://github.com/macro-inc/macro/pull/9538), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Opening a booking receipt link in the desktop app could leave the user stuck: the page reported that the booking could not load, the title bar's back and forward buttons were disabled, and only a restart got them out.

Two separate defects combine here:

- Booking routes render outside the split layout, so the title bar has no split history to act on, and the `Back to Macro` exit only showed on native mobile.
- Receipt links carry their private token in the URL fragment (`/app/booking/<id>#<token>`, the form written into calendar invites), and the native link bridge dropped it. The web parser kept only the path and query. The Rust parser treated any fragment as the route, sending the link to a path named after the token.

MACRO-4727

## Fix

- `public-booking-shell.tsx`: show `Back to Macro` in every native shell, not only on mobile. Framed booking dialogs and browser pages still omit it.
- `macroAppUrl.ts`, `navigation.ts`: carry the fragment through the `navigate` event and into the route, including the Android post-login redirect.
- `scheme.rs`: read a route from a fragment only when it starts with `/`; otherwise keep the URL path and pass the fragment along. `NavigatePayload` gains an optional `fragment`, omitted when absent.

The title bar's chevrons stay disabled on booking routes; the exit is the same control mobile already uses.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/macroAppUrl.test.ts`
- `apps/web/src/lib/tauri/macroLinkInterceptor.test.ts`
- `apps/web/src/lib/tauri/navigation.test.ts`
- `apps/web/src/routes/public-booking-shell.test.tsx`
- `apps/web/tauri/navigation_plugin/src/tests.rs`

## Prior art

_not recorded_
