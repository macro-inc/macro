---
pr: 10728
title: "fix(desktop): open external links through a native command"
date: 2026-11-13
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): open external links through a native command

[#10728](https://github.com/macro-inc/macro/pull/10728), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Follow-up to #10719, which made desktop open external links as a popup request instead of navigating the app page. On Linux WebKitGTK a popup request needs a live user gesture, so a URL opened after an awaited request (for example an OAuth start) would open nothing.

## Fix

- New `open_external_url` app command, `MacroNavigationPlugin::open_external`: the same policy as the new-window hook (external URLs to the system browser with the same URL transform, app links as a `navigate` event, blocked schemes ignored), with no popup and no page navigation, so no user gesture is needed and `beforeunload` never runs.
- Desktop `openExternalUrl` sends absolute URLs to it. Anything else (typed link text such as `example.com`) opens as a popup at once, while the click's gesture is live.
- If the command is missing (a native shell older than it) or fails, the URL opens as a popup, as on `main`; WebKitGTK may drop that popup after the await, as it does today. Failures other than a missing command go to telemetry. Listed in `native-commands.json`.
- Mobile never calls the command (it keeps the same-window navigation), hence `skip-ios-update` / `skip-android-update`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/url.test.ts`
- `apps/web/tauri/navigation_plugin/src/tests.rs`

## Prior art

_not recorded_
